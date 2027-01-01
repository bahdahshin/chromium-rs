// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `page_ad_density_tracker`, ported from
//! `page_ad_density_tracker_unittest.cc`. The tests that the C++ runs with
//! `SingleThreadTaskEnvironment` and `MOCK_TIME` use a `TestClock`, and
//! `FastForwardBy` becomes `TestClock::advance`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{Clock, TestClock, TimeDelta};
use ui_gfx_s2::geometry::rect::Rect;

use super::{log_ad_density_stats, PageAdDensityTracker, RectId};
use crate::time_weighted_univariate_stats::TimeWeightedUnivariateStats;

const RECT_ID_1: RectId = 1;
const RECT_ID_2: RectId = 2;
const RECT_ID_3: RectId = 3;

/// `base::Seconds(n)`.
fn seconds(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

/// A mock clock shared by the tracker and the test, like
/// `SingleThreadTaskEnvironment` with `MOCK_TIME`.
fn mock_clock() -> (TestClock, Option<Rc<dyn Clock>>) {
    let clock = TestClock::default();
    let shared: Option<Rc<dyn Clock>> = Some(Rc::new(clock.clone()));
    (clock, shared)
}

/// `EXPECT_DOUBLE_EQ`: equal within 4 units in the last place.
fn assert_double_eq(actual: f64, expected: f64) {
    fn ordered(x: f64) -> i64 {
        let bits = x.to_bits() as i64;
        if bits < 0 {
            i64::MIN.wrapping_sub(bits)
        } else {
            bits
        }
    }
    let distance = ordered(actual)
        .wrapping_sub(ordered(expected))
        .unsigned_abs();
    assert!(
        actual == expected || (!actual.is_nan() && !expected.is_nan() && distance <= 4),
        "expected {expected}, got {actual}"
    );
}

fn rects(items: &[(RectId, Rect)]) -> BTreeMap<RectId, Rect> {
    items.iter().copied().collect()
}

/// The viewport ad density by area mean, after the tracker was finalized.
fn viewport_density_mean(tracker: &mut PageAdDensityTracker) -> f64 {
    tracker
        .get_viewport_ad_density_by_area_stats()
        .expect("viewport ad density is calculated")
        .mean
}

/// The viewport ad count mean, after the tracker was finalized.
fn viewport_count_mean(tracker: &mut PageAdDensityTracker) -> f64 {
    tracker
        .get_viewport_ad_count_stats()
        .expect("viewport ad count is calculated")
        .mean
}

// The VLOG(2) message is off, so `log_ad_density_stats` builds nothing. It
// must not call `calculate_stats`, which flushes the outstanding time.
#[test]
fn log_ad_density_stats_is_off() {
    let (clock, shared) = mock_clock();
    let mut stats = TimeWeightedUnivariateStats::new(shared);
    stats.add_sample(10.0);
    clock.advance(seconds(1));
    assert!(log_ad_density_stats("page-ad-density by area", 10, &mut stats).is_none());
    // The sample is still the last one, and its time is still outstanding.
    assert_eq!(stats.last_sample(), Some(10.0));
    assert_eq!(stats.maximum_value(), Some(10.0));
}

#[test]
fn multiple_rects_max_density() {
    let mut tracker = PageAdDensityTracker::new(true, None);

    // Page ad density is std::nullopt before there is a main frame or subframes.
    assert!(tracker.max_page_ad_density_by_area().is_none());

    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 100, 10))]));
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(10));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(10));

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_2, Rect::from_xywh(50, 0, 100, 20))]));
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(15));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(20));

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_3, Rect::from_xywh(50, 50, 50, 50))]));
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(40));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(70));

    // Removing a rect should not change the maximum ad density.
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_3, Rect::default())]));
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(40));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(70));
}

// Remove a rect that was added twice, the second RemoveRect is
// ignored as it is no longer being tracked.
#[test]
fn remove_rect_twice_second_remove_ignored() {
    let mut tracker = PageAdDensityTracker::new(true, None);

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 100, 10))]));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::default())]));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::default())]));
}

// Ensures that two rects with the same dimensions hash to different
// values in the density tracker's frame set.
#[test]
fn seperate_rects_same_dimensions() {
    let mut tracker = PageAdDensityTracker::new(true, None);

    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, 100, 100));

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 100, 10))]));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_2, Rect::from_xywh(0, 0, 100, 10))]));
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(10));

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::default())]));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_2, Rect::default())]));
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(10));
}

// Create 2 rects whose total area overflow an int.
#[test]
fn two_rects_overflow_total_area_and_height() {
    let mut tracker = PageAdDensityTracker::new(true, None);

    tracker.update_main_frame_ad_rects(&rects(&[
        (RECT_ID_1, Rect::from_xywh(i32::MIN, 0, i32::MAX, i32::MAX)),
        (
            RECT_ID_2,
            Rect::from_xywh(i32::MIN, i32::MAX, i32::MAX, i32::MAX),
        ),
    ]));

    // Update main frame rect to force a calculation.
    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, 100, 100));

    // Density should be 0, as there's no intersected area.
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(0));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(0));
}

// Add a main frame rect whose area overflow an int.
#[test]
fn overflow_total_area_and_height() {
    let mut tracker = PageAdDensityTracker::new(true, None);

    tracker.update_main_frame_ad_rects(&rects(&[(
        RECT_ID_1,
        Rect::from_xywh(0, 0, i32::MAX, i32::MAX),
    )]));

    // Update main frame rect to force a calculation.
    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, i32::MAX, i32::MAX));

    // Density should not be updated as the sum of area or height overflows.
    assert!(tracker.max_page_ad_density_by_area().is_none());
    assert!(tracker.max_page_ad_density_by_height().is_none());
}

// Regression test for crbug.com/1241038 (i.e. potential DCHECK failure if a
// line segment starts at position -1).
#[test]
fn rect_at_special_position() {
    let mut tracker = PageAdDensityTracker::new(true, None);

    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, 100, 100));

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(-1, -1, 1, 1))]));

    assert_eq!(tracker.max_page_ad_density_by_area(), Some(0));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(0));
}

// Add a viewport rect whose area overflow an int.
#[test]
fn viewport_ad_density_overflow_viewport_area() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_ad_rects(&rects(&[(
        RECT_ID_1,
        Rect::from_xywh(0, 0, i32::MAX, i32::MAX),
    )]));

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, i32::MAX, i32::MAX));

    clock.advance(seconds(1));
    tracker.finalize();

    // Density should not be updated as the sum of area overflows.
    assert!(tracker.get_viewport_ad_density_by_area_stats().is_none());
}

#[test]
fn viewport_ad_density_rect_same_size() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 100, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 100.0);
}

#[test]
fn viewport_ad_density_rect_half_size() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 50.0);
}

#[test]
fn viewport_ad_density_rect_out_of_viewport() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(100, 0, 100, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 0.0);
}

#[test]
fn viewport_ad_density_rect_clips_viewport() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(50, 50, 100, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 25.0);
}

#[test]
fn viewport_ad_density_two_rects_clip_viewport() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[
        (RECT_ID_1, Rect::from_xywh(30, 70, 100, 100)),
        (RECT_ID_2, Rect::from_xywh(70, 30, 100, 100)),
    ]));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 33.0);
}

#[test]
fn average_viewport_ad_density_no_time_lapse_since_page_load() {
    let (_clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));

    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 0.0);
}

#[test]
fn average_viewport_ad_density_no_viewport_rect_update() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));
    clock.advance(seconds(1));

    tracker.finalize();
    assert!(tracker.get_viewport_ad_density_by_area_stats().is_none());
}

#[test]
fn average_viewport_ad_density_no_ad_rect_update() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    clock.advance(seconds(1));

    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 0.0);
}

#[test]
fn average_viewport_ad_density_calculate_in_one_second_and_immediate_query() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    clock.advance(seconds(1));

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 50));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));

    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 0.0);
}

#[test]
fn average_viewport_ad_density_calculate_in_one_second_and_query_later() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    clock.advance(seconds(1));

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 50));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));

    clock.advance(seconds(1));

    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 50.0);
}

#[test]
fn average_viewport_ad_density_viewport_rect_size_update() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));

    clock.advance(seconds(1));

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 50));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 75.0);
}

#[test]
fn average_viewport_ad_density_viewport_rect_offset_update() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));
    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 50));

    clock.advance(seconds(1));

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(50, 50, 50, 50));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 50.0);
}

#[test]
fn average_viewport_ad_density_ad_rect_update() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));
    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 100));

    clock.advance(seconds(1));

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), 75.0);
}

#[test]
fn average_viewport_ad_density_rect_removed_and_recalculate_density() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));
    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 100));

    clock.advance(seconds(1));

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::default())]));

    clock.advance(seconds(1));
    tracker.finalize();

    assert_double_eq(viewport_density_mean(&mut tracker), 25.0);
}

#[test]
fn average_viewport_ad_density_multiple_unequal_time_periods() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 50))]));
    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 50, 100));

    clock.advance(seconds(1));

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(25, 0, 50, 100));

    clock.advance(seconds(2));

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(50, 0, 50, 100));

    clock.advance(seconds(3));
    tracker.finalize();
    assert_double_eq(
        viewport_density_mean(&mut tracker),
        (50.0 * 1.0 + 25.0 * 2.0) / 6.0,
    );
}

#[test]
fn average_viewport_ad_density_multiple_rects_in_viewport_rect() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(50, 0, 50, 100));

    tracker.update_main_frame_ad_rects(&rects(&[
        // Rect(1) is not within the viewport.
        (RECT_ID_1, Rect::from_xywh(0, 0, 50, 50)),
        // Rect(2) occupy 1/4 of the viewport.
        (RECT_ID_2, Rect::from_xywh(25, 0, 50, 50)),
        // Rect(3) occupy 1/4 of the viewport; 1/8 of the viewport is occupied by
        // both Rect(2) and Rect(3)
        (RECT_ID_3, Rect::from_xywh(25, 25, 50, 50)),
    ]));

    clock.advance(seconds(1));
    tracker.finalize();
    assert_double_eq(viewport_density_mean(&mut tracker), (3 * 100 / 8) as f64);
}

#[test]
fn rect_event_check_top_and_bottom_iterator() {
    let mut tracker = PageAdDensityTracker::new(true, None);
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 10))]));

    let set_its = tracker
        .rect_events_iterators
        .get(&RECT_ID_1)
        .expect("rect 1 is tracked");
    // The top iterator points to the top edge, the bottom one to the bottom.
    assert!(!set_its.top.is_bottom);
    assert!(set_its.bottom.is_bottom);
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::default())]));
}

#[test]
fn average_viewport_ad_density_on_hidden_and_shown() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 100))]));

    clock.advance(seconds(1));

    // Go hidden. Stats for the first second should be accumulated.
    tracker.on_hidden();

    // Stay hidden for 2s
    clock.advance(seconds(2));

    // Go visible again. Density should be recalculated.
    tracker.on_shown();
    clock.advance(seconds(1));

    tracker.finalize();

    // Total visible time = 2s
    // (50% * 1s) + (50% * 1s) = 100
    // Average = 100 / 2.0 = 50.0
    assert_double_eq(viewport_density_mean(&mut tracker), 50.0);
}

#[test]
fn average_viewport_ad_density_ad_rect_update_while_hidden() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 80, 100))]));

    clock.advance(seconds(1));

    // Go hidden.
    tracker.on_hidden();

    // Update ad rect while hidden.
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 20, 100))]));

    // Stay hidden for 1s
    clock.advance(seconds(1));

    // Go visible. Density should be recalculated.
    tracker.on_shown();
    clock.advance(seconds(2));

    tracker.finalize();

    // Total visible time = 3s
    // (80% * 1s) + (20% * 2s) = 80 + 40 = 120
    // Average = 120 / 3.0 = 40.0
    assert_double_eq(viewport_density_mean(&mut tracker), 40.0);
}

#[test]
fn max_page_ad_density_on_hidden_and_shown() {
    let mut tracker = PageAdDensityTracker::new(true, None);

    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 10, 100))]));

    // Initial max density is 10.
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(10));

    // Go hidden.
    tracker.on_hidden();

    // Update ad rect to a larger size while hidden. Max density should not
    // update because calculations are skipped.
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 30, 100))]));
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(10));

    // Go visible again. This should trigger recalculation. Max value is updated.
    tracker.on_shown();
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(30));
}

#[test]
fn start_in_background_calculations_deferred_until_shown() {
    let (clock, shared) = mock_clock();

    // Construct the tracker for a page that starts in the background.
    let mut tracker = PageAdDensityTracker::new(false, shared);

    // Update rects and check densities. They should be at their default values
    // because the page is backgrounded.
    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 50, 100))]));

    assert!(tracker.max_page_ad_density_by_area().is_none());
    assert!(tracker.max_page_ad_density_by_height().is_none());

    // Stay hidden for 1s
    clock.advance(seconds(1));

    // Now, bring the page to the foreground.
    tracker.on_shown();

    // Check densities again. They should be calculated now.
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(50));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(100));

    // Stay visible for 1s
    clock.advance(seconds(1));
    tracker.finalize();

    // Total visible time = 1s
    // 50% * 1s = 50
    // Average = 50 / 1.0 = 50.0
    assert_double_eq(viewport_density_mean(&mut tracker), 50.0);
}

#[test]
fn viewport_ad_count_single_ad() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 200, 200));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(10, 10, 100, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();

    assert_double_eq(viewport_count_mean(&mut tracker), 1.0);
}

#[test]
fn viewport_ad_count_multiple_ads() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 300, 300));
    tracker.update_main_frame_ad_rects(&rects(&[
        (RECT_ID_1, Rect::from_xywh(10, 10, 100, 100)),
        (RECT_ID_2, Rect::from_xywh(150, 150, 100, 100)),
    ]));

    clock.advance(seconds(1));
    tracker.finalize();

    assert_double_eq(viewport_count_mean(&mut tracker), 2.0);
}

#[test]
fn viewport_ad_count_ad_out_of_viewport() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 100, 100, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();

    // Ad is outside the viewport, so the count should be 0.
    assert_double_eq(viewport_count_mean(&mut tracker), 0.0);
}

#[test]
fn viewport_ad_count_partial_viewport_overlap() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));

    // Ad intersects the bottom right corner of the viewport.
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(80, 80, 100, 100))]));

    clock.advance(seconds(1));
    tracker.finalize();

    // A partially overlapping ad is still counted as 1 whole ad.
    assert_double_eq(viewport_count_mean(&mut tracker), 1.0);
}

#[test]
fn viewport_ad_count_overlapping_ads() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 200, 200));
    tracker.update_main_frame_ad_rects(&rects(&[
        (RECT_ID_1, Rect::from_xywh(10, 10, 100, 100)),
        // Overlaps kRectId1
        (RECT_ID_2, Rect::from_xywh(20, 20, 100, 100)),
    ]));

    clock.advance(seconds(1));
    tracker.finalize();

    // Unlike area density, the count should be 2 because there are two distinct
    // rects.
    assert_double_eq(viewport_count_mean(&mut tracker), 2.0);
}

#[test]
fn viewport_ad_count_time_weighted_average() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 100, 100));
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 100, 100))]));

    clock.advance(seconds(1));

    // Scroll the viewport so the ad is no longer visible.
    tracker.update_main_frame_viewport_rect(Rect::from_xywh(200, 200, 100, 100));

    clock.advance(seconds(1));

    tracker.finalize();

    // 1 ad for 1 second, 0 ads for 1 second. Average = 0.5.
    assert_double_eq(viewport_count_mean(&mut tracker), 0.5);
}

#[test]
fn viewport_ad_count_small_ad_excluded_from_count_but_included_in_density() {
    let (clock, shared) = mock_clock();
    let mut tracker = PageAdDensityTracker::new(true, shared);

    tracker.update_main_frame_rect(Rect::from_xywh(0, 0, 300, 100));
    tracker.update_main_frame_viewport_rect(Rect::from_xywh(0, 0, 300, 100));

    // A 60x60 ad (area 3,600 < 10,000 minimum threshold) is excluded from ad
    // count, but still contributes to page and viewport ad density (12% by
    // area, 60% by height).
    tracker.update_main_frame_ad_rects(&rects(&[(RECT_ID_1, Rect::from_xywh(0, 0, 60, 60))]));
    assert_eq!(tracker.get_live_stats().viewport_ad_count, 0);
    assert_eq!(tracker.get_live_stats().viewport_ad_density_by_area, 12);
    assert_eq!(tracker.max_page_ad_density_by_area(), Some(12));
    assert_eq!(tracker.max_page_ad_density_by_height(), Some(60));

    clock.advance(seconds(1));

    // A thin 300x30 control bar (area 9,000 < 10,000) is also excluded from ad
    // count, whereas a standard 300x50 mobile banner (area 15,000 >= 10,000) is
    // counted.
    tracker.update_main_frame_ad_rects(&rects(&[
        (RECT_ID_1, Rect::from_xywh(0, 0, 300, 30)),
        (RECT_ID_2, Rect::from_xywh(0, 30, 300, 50)),
    ]));
    assert_eq!(tracker.get_live_stats().viewport_ad_count, 1);
    assert_eq!(tracker.get_live_stats().viewport_ad_density_by_area, 80);

    clock.advance(seconds(1));
    tracker.finalize();

    // 0 countable ads for 1s, 1 countable ad for 1s -> average = 0.5.
    assert_double_eq(viewport_count_mean(&mut tracker), 0.5);
    // 12% density for 1s, 80% density for 1s -> average = 46.0.
    assert_double_eq(viewport_density_mean(&mut tracker), 46.0);
}
