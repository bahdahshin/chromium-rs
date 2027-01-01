// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/browser/observers/ad_metrics/
//! page_ad_density_tracker.{h,cc}`.
//!
//! The C++ keeps `std::set`s of rect events and segment events, and iterators
//! into them. Here the sets are `BTreeSet`s ordered the same way, and the maps
//! keep copies of the events they inserted, which are removed by their key.
//!
//! The clock is an `Option<Rc<dyn Clock>>`: `None` gives the system clock, as
//! `base::DefaultTickClock` does in the C++.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::time::Clock;
use ui_gfx_s2::geometry::rect::Rect;

use crate::time_weighted_univariate_stats::{DistributionMoments, TimeWeightedUnivariateStats};

/// `PageAdDensityTracker::RectId`.
pub type RectId = i32;

/// Minimum area threshold to include an ad in 'ad count'. This filters out
/// small peripheral UI elements (e.g. video control buttons) while retaining the
/// smallest standard IAB display ads (such as 320x50 mobile banners). Reported
/// rectangles are in CSS pixels.
const MINIMUM_AD_COUNT_AREA_CSS_PIXELS: u64 = 10000;

/// The most rects that are tracked at one time. Checked before a rect is added,
/// so up to one more than this can be tracked.
const MAX_RECTS_TRACKED: usize = 50;

/// `PageAdDensityTracker::AdDensityCalculationResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdDensityCalculationResult {
    pub ad_density_by_height: Option<i32>,
    pub ad_density_by_area: Option<i32>,
    pub ad_count: Option<i32>,
}

/// `PageAdDensityTracker::LiveStats`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveStats {
    /// The viewport ad density by area, represented as a percentage (an integer
    /// between 0 and 100).
    pub viewport_ad_density_by_area: i32,

    /// The time-weighted average of the viewport ad density by area, measured
    /// across the duration of the page.
    pub average_viewport_ad_density_by_area: f64,

    /// The number of ads currently visible within the viewport.
    pub viewport_ad_count: i32,

    /// The time-weighted average of the viewport ad count, measured across the
    /// duration of the page.
    pub average_viewport_ad_count: f64,
}

/// `CalculateIntersectedLength`: the length of the overlap of two ranges.
fn calculate_intersected_length(start1: i32, end1: i32, start2: i32, end2: i32) -> i32 {
    debug_assert!(start1 <= end1);
    debug_assert!(start2 <= end2);

    end1.min(end2).wrapping_sub(start1.max(start2)).max(0)
}

/// `base::ClampRound`: rounds to the nearest integer, saturating at the ends.
fn clamp_round(value: f64) -> i64 {
    value.round() as i64
}

/// Whether the C++ `VLOG(2)` output is on. It is off in a default run, and this
/// crate has no logger, so the message of `log_ad_density_stats` is not built.
const VLOG_2_IS_ON: bool = false;

/// `LogAdDensityStats`: the message that the C++ writes at `VLOG(2)`, or `None`
/// when that output is off. The C++ calls `CalculateStats()` only when the
/// output is on, and `CalculateStats()` flushes the outstanding time into the
/// statistics, so the port does not call it either.
fn log_ad_density_stats(
    name: &str,
    last_density: i32,
    stats: &mut TimeWeightedUnivariateStats,
) -> Option<String> {
    if !VLOG_2_IS_ON {
        return None;
    }
    let moments = stats.calculate_stats();
    let maximum_value = stats.maximum_value();
    let (Some(moments), Some(maximum_value)) = (moments, maximum_value) else {
        // The C++ CHECKs both values, and they exist after a sample is added.
        return None;
    };
    Some(format!(
        "{name}: {last_density} (max: {}, mean: {}, variance: {}, skewness: {}, kurtosis: {})",
        clamp_round(maximum_value),
        clamp_round(moments.mean),
        clamp_round(moments.variance),
        clamp_round(moments.skewness),
        clamp_round(moments.excess_kurtosis),
    ))
}

/// An event to process corresponding to the top or bottom of each rect.
#[derive(Clone, Copy, Debug)]
struct RectEvent {
    /// A unique identifier set when adding and removing rect events
    /// corresponding to a single rect.
    rect_id: RectId,
    is_bottom: bool,
    rect: Rect,
}

impl RectEvent {
    fn new(rect_id: RectId, is_bottom: bool, rect: Rect) -> Self {
        Self {
            rect_id,
            is_bottom,
            rect,
        }
    }

    /// The y value of the segment that the event is for.
    fn y(&self) -> i32 {
        if self.is_bottom {
            self.rect.bottom()
        } else {
            self.rect.y()
        }
    }
}

// RectEvents are sorted by descending y value of the segment associated with
// the event, and then by rect_id.
impl Ord for RectEvent {
    fn cmp(&self, rhs: &Self) -> Ordering {
        let lhs_y = self.y();
        let rhs_y = rhs.y();
        if lhs_y == rhs_y {
            self.rect_id.cmp(&rhs.rect_id)
        } else {
            rhs_y.cmp(&lhs_y)
        }
    }
}

impl PartialOrd for RectEvent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for RectEvent {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for RectEvent {}

/// The events of one rect in the set, for efficient removal by `rect_id`.
#[derive(Clone, Copy, Debug)]
struct RectEventSetIterators {
    top: RectEvent,
    bottom: RectEvent,
}

/// An event to process corresponding to the left or right point of each line
/// segment.
#[derive(Clone, Copy, Debug)]
struct SegmentEvent {
    segment_id: RectId,
    pos: i32,
    is_segment_start: bool,
}

// Tiebreak with position with `segment_id`.
impl Ord for SegmentEvent {
    fn cmp(&self, rhs: &Self) -> Ordering {
        if self.pos == rhs.pos {
            // We do not have 0-length segment.
            self.segment_id.cmp(&rhs.segment_id)
        } else {
            self.pos.cmp(&rhs.pos)
        }
    }
}

impl PartialOrd for SegmentEvent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for SegmentEvent {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for SegmentEvent {}

/// Calculates the combined length of a set of line segments within boundaries.
/// This counts each overlapping area a single time and does not include areas
/// where there is no line segment.
///
/// Segment length calculation could be optimized further (C++ note).
/// AddSegment and RemoveSegment are both logarithmic operations, making this
/// linearithmic with the number of segments. However the expected number
/// of segments at any given time in the density calculation is low.
struct BoundedSegmentLength {
    bound_start: i32,
    bound_end: i32,
    active_segments: BTreeSet<SegmentEvent>,
    /// Map from the segment_id passed by user to its start and end events.
    segment_event_iterators: BTreeMap<RectId, (SegmentEvent, SegmentEvent)>,
}

impl BoundedSegmentLength {
    fn new(bound_start: i32, bound_end: i32) -> Self {
        debug_assert!(bound_start <= bound_end);
        Self {
            bound_start,
            bound_end,
            active_segments: BTreeSet::new(),
            segment_event_iterators: BTreeMap::new(),
        }
    }

    /// Add a line segment to the set of active line segments, the segment
    /// corresponds to the bottom or top of a rect.
    fn add_segment(&mut self, segment_id: RectId, start: i32, end: i32) {
        debug_assert!(start <= end);

        let clipped_start = self.bound_start.max(start);
        let clipped_end = self.bound_end.min(end);
        if clipped_start >= clipped_end {
            return;
        }

        let start_event = SegmentEvent {
            segment_id,
            pos: clipped_start,
            is_segment_start: true,
        };
        let end_event = SegmentEvent {
            segment_id,
            pos: clipped_end,
            is_segment_start: false,
        };
        self.active_segments.insert(start_event);
        self.active_segments.insert(end_event);

        self.segment_event_iterators
            .entry(segment_id)
            .or_insert((start_event, end_event));
    }

    /// Remove a segment from the set of active line segments.
    fn remove_segment(&mut self, segment_id: RectId) {
        let Some((start_event, end_event)) = self.segment_event_iterators.remove(&segment_id)
        else {
            return;
        };
        self.active_segments.remove(&start_event);
        self.active_segments.remove(&end_event);
    }

    /// Calculate the combined length of segments in the active set of segments
    /// by iterating over the sorted set of segment events. Returns `None` if
    /// the length overflows an `i32`.
    fn length(&self) -> Option<i32> {
        let mut length: Option<i32> = Some(0);
        let mut last_event_pos: Option<i32> = None;
        let mut num_active: i32 = 0;
        for segment_event in &self.active_segments {
            let last_pos = match last_event_pos {
                Some(pos) => pos,
                None => {
                    debug_assert!(segment_event.is_segment_start);
                    segment_event.pos
                }
            };

            if num_active > 0 {
                let step = segment_event.pos.wrapping_sub(last_pos);
                length = length.and_then(|total| total.checked_add(step));
            }

            last_event_pos = Some(segment_event.pos);
            if segment_event.is_segment_start {
                num_active += 1;
            } else {
                num_active -= 1;
            }
        }
        length
    }
}

/// Tracks the ad density of a page through the page's lifecycle.
/// It has the following usage:
///    1. Set subframe, mainframe, and viewport rects using operations
///       (UpdateMainFrameAdRects, UpdateMainFrameRect,
///       UpdateMainFrameViewportRect).
///    2. When the main frame rect or a subframe rect is updated, get current
///       page ad density using CalculatePageAdDensity.
///    3. When the main frame viewport rect or a subframe rect is updated, get
///       current viewport ad density using CalculateViewportAdDensity.
pub struct PageAdDensityTracker {
    /// Maintain a sorted set of rect events for use in calculating ad area.
    rect_events: BTreeSet<RectEvent>,

    /// Map from rect_id to the events of the rect in `rect_events`. This allows
    /// efficient removal according to rect_id.
    rect_events_iterators: BTreeMap<RectId, RectEventSetIterators>,

    /// The last main frame size (a rectangle at position (0,0)).
    last_main_frame_rect: Rect,

    /// The last main frame viewport rectangle in `last_main_frame_rect`'s
    /// coordinate system.
    last_main_frame_viewport_rect: Rect,

    /// Distribution statistics of page and viewport ad density.
    page_ad_density_by_area_stats: TimeWeightedUnivariateStats,
    page_ad_density_by_height_stats: TimeWeightedUnivariateStats,
    viewport_ad_density_by_area_stats: TimeWeightedUnivariateStats,
    viewport_ad_count_stats: TimeWeightedUnivariateStats,

    finalize_called: bool,

    /// Whether the page is in foreground.
    is_in_foreground: bool,
}

impl PageAdDensityTracker {
    /// `clock` is `None` for the system clock.
    pub fn new(is_in_foreground: bool, clock: Option<Rc<dyn Clock>>) -> Self {
        let mut tracker = Self {
            rect_events: BTreeSet::new(),
            rect_events_iterators: BTreeMap::new(),
            last_main_frame_rect: Rect::default(),
            last_main_frame_viewport_rect: Rect::default(),
            page_ad_density_by_area_stats: TimeWeightedUnivariateStats::new(clock.clone()),
            page_ad_density_by_height_stats: TimeWeightedUnivariateStats::new(clock.clone()),
            viewport_ad_density_by_area_stats: TimeWeightedUnivariateStats::new(clock.clone()),
            viewport_ad_count_stats: TimeWeightedUnivariateStats::new(clock),
            finalize_called: false,
            is_in_foreground,
        };
        if !tracker.is_in_foreground {
            tracker.pause_stats();
        }
        tracker
    }

    pub fn get_live_stats(&mut self) -> LiveStats {
        let density_stats = self.viewport_ad_density_by_area_stats.calculate_stats();
        let average_density = density_stats.map_or(0.0, |stats| stats.mean);

        let count_stats = self.viewport_ad_count_stats.calculate_stats();
        let average_count = count_stats.map_or(0.0, |stats| stats.mean);

        LiveStats {
            viewport_ad_density_by_area: self
                .viewport_ad_density_by_area_stats
                .last_sample()
                .unwrap_or(0.0) as i32,
            average_viewport_ad_density_by_area: average_density,
            viewport_ad_count: self.viewport_ad_count_stats.last_sample().unwrap_or(0.0) as i32,
            average_viewport_ad_count: average_count,
        }
    }

    /// Accumulates the last-measured viewport ad density and pauses further
    /// tracking. Called when the page becomes hidden from view
    /// (e.g., tab is backgrounded).
    pub fn on_hidden(&mut self) {
        debug_assert!(self.is_in_foreground);

        self.pause_stats();

        self.is_in_foreground = false;
    }

    /// Starts or resumes ad density tracking. Called when the page becomes
    /// visible (e.g., tab is foregrounded).
    pub fn on_shown(&mut self) {
        debug_assert!(!self.is_in_foreground);
        self.is_in_foreground = true;

        self.page_ad_density_by_area_stats.resume();
        self.page_ad_density_by_height_stats.resume();
        self.viewport_ad_density_by_area_stats.resume();
        self.viewport_ad_count_stats.resume();

        // Recalculate densities now that the page is visible. This ensures that
        // any ad rectangles added or changed while the page was hidden will be
        // accounted for in the metrics from this point forward.
        self.calculate_page_ad_density();
        self.calculate_viewport_ad_density();
    }

    /// Operations to track the main frame dimensions. The main frame rect has
    /// to be set to calculate the page ad density.
    pub fn update_main_frame_rect(&mut self, rect: Rect) {
        if rect == self.last_main_frame_rect {
            return;
        }

        self.last_main_frame_rect = rect;

        if self.is_in_foreground {
            self.calculate_page_ad_density();
        }
    }

    /// Operations to track the main frame viewport position and dimensions.
    /// This rect has to be set to calculate the viewport ad density.
    pub fn update_main_frame_viewport_rect(&mut self, rect: Rect) {
        if rect == self.last_main_frame_viewport_rect {
            return;
        }

        self.last_main_frame_viewport_rect = rect;

        if self.is_in_foreground {
            self.calculate_viewport_ad_density();
        }
    }

    /// Operations to track the main frame ad rectangles' position and
    /// dimensions.
    pub fn update_main_frame_ad_rects(&mut self, main_frame_ad_rects: &BTreeMap<RectId, Rect>) {
        for (&element_id, &rect) in main_frame_ad_rects {
            let rect_id = element_id;

            self.remove_rect(rect_id);

            if !rect.is_empty() {
                self.add_rect(rect_id, rect);
            }
        }

        if self.is_in_foreground {
            self.calculate_page_ad_density();
            self.calculate_viewport_ad_density();
        }
    }

    /// Returns the density by height, as a value from 0-100. If the density
    /// calculation fails (i.e. no main frame size), this returns `None`.
    /// Percentage density by height is calculated as the the combined height of
    /// ads divided by the page's height.
    pub fn max_page_ad_density_by_height(&self) -> Option<i32> {
        self.page_ad_density_by_height_stats
            .maximum_value()
            .map(|max_value| max_value as i32)
    }

    /// Returns the density by area, as a value from 0-100. If the density
    /// calculation fails (i.e. no main frame size), this returns `None`.
    pub fn max_page_ad_density_by_area(&self) -> Option<i32> {
        self.page_ad_density_by_area_stats
            .maximum_value()
            .map(|max_value| max_value as i32)
    }

    /// Returns the distribution moments of the viewport ad density by area.
    /// Returns `None` if the density calculation didn't happen (i.e. no main
    /// frame viewport).
    pub fn get_viewport_ad_density_by_area_stats(&mut self) -> Option<DistributionMoments> {
        debug_assert!(self.finalize_called);
        self.viewport_ad_density_by_area_stats.calculate_stats()
    }

    /// Returns the distribution moments of the viewport ad count. Returns
    /// `None` if the calculation didn't happen (i.e. no main frame viewport).
    pub fn get_viewport_ad_count_stats(&mut self) -> Option<DistributionMoments> {
        debug_assert!(self.finalize_called);
        self.viewport_ad_count_stats.calculate_stats()
    }

    /// Called at the end of the page load to finalize metrics measurement.
    pub fn finalize(&mut self) {
        debug_assert!(!self.finalize_called);

        if self.is_in_foreground {
            self.pause_stats();
        }

        self.finalize_called = true;
    }

    /// Adds the rect to the internal bookkeeping.
    fn add_rect(&mut self, rect_id: RectId, rect: Rect) {
        // Check that we do not already have rect events for the rect.
        debug_assert!(!self.rect_events_iterators.contains_key(&rect_id));

        // We do not track empty rects.
        if rect.is_empty() {
            return;
        }

        // Limit the maximum number of rects tracked to 50 due to poor worst
        // case performance.
        if self.rect_events_iterators.len() > MAX_RECTS_TRACKED {
            return;
        }

        let top = RectEvent::new(rect_id, false, rect);
        let bottom = RectEvent::new(rect_id, true, rect);
        self.rect_events.insert(top);
        self.rect_events.insert(bottom);
        self.rect_events_iterators
            .entry(rect_id)
            .or_insert(RectEventSetIterators { top, bottom });
    }

    /// Removes the rect from the internal bookkeeping. No-op if it isn't
    /// currently being tracked.
    fn remove_rect(&mut self, rect_id: RectId) {
        let Some(set_its) = self.rect_events_iterators.remove(&rect_id) else {
            return;
        };
        self.rect_events.remove(&set_its.top);
        self.rect_events.remove(&set_its.bottom);
    }

    fn pause_stats(&mut self) {
        self.page_ad_density_by_area_stats.pause();
        self.page_ad_density_by_height_stats.pause();
        self.viewport_ad_density_by_area_stats.pause();
        self.viewport_ad_count_stats.pause();
    }

    fn calculate_page_ad_density(&mut self) {
        debug_assert!(self.is_in_foreground);

        let result = self.calculate_density_within(self.last_main_frame_rect);

        if let Some(density) = result.ad_density_by_area {
            self.page_ad_density_by_area_stats
                .add_sample(f64::from(density));

            let _ = log_ad_density_stats(
                "page-ad-density by area",
                density,
                &mut self.page_ad_density_by_area_stats,
            );
        }

        if let Some(density) = result.ad_density_by_height {
            self.page_ad_density_by_height_stats
                .add_sample(f64::from(density));

            let _ = log_ad_density_stats(
                "page-ad-density by height",
                density,
                &mut self.page_ad_density_by_height_stats,
            );
        }
    }

    fn calculate_viewport_ad_density(&mut self) {
        debug_assert!(self.is_in_foreground);

        let result = self.calculate_density_within(self.last_main_frame_viewport_rect);

        if let Some(density) = result.ad_density_by_area {
            self.viewport_ad_density_by_area_stats
                .add_sample(f64::from(density));

            let _ = log_ad_density_stats(
                "viewport-ad-density by area",
                density,
                &mut self.viewport_ad_density_by_area_stats,
            );
        }

        if let Some(count) = result.ad_count {
            self.viewport_ad_count_stats.add_sample(f64::from(count));

            let _ = log_ad_density_stats(
                "viewport-ad-count",
                count,
                &mut self.viewport_ad_count_stats,
            );
        }
    }

    /// Ad density measurement uses a modified Bentley's Algorithm, the high
    /// level approach is described on: <http://jeffe.cs.illinois.edu/open/klee.html>.
    fn calculate_density_within(&self, bounding_rect: Rect) -> AdDensityCalculationResult {
        // Cannot calculate density if `bounding_rect` is empty.
        if bounding_rect.is_empty() {
            return AdDensityCalculationResult::default();
        }

        // O(N) pass to check if any ad rectangle intersects `bounding_rect`,
        // and to count intersecting ad rectangles that meet the minimum area
        // threshold.
        let mut has_intersecting_ad = false;
        let mut ad_count: i32 = 0;
        for set_its in self.rect_events_iterators.values() {
            // `top` holds the original rect.
            let rect = set_its.top.rect;
            if bounding_rect.intersects(&rect) {
                has_intersecting_ad = true;
                if rect.size().area64() >= MINIMUM_AD_COUNT_AREA_CSS_PIXELS {
                    ad_count += 1;
                }
            }
        }

        let mut result = AdDensityCalculationResult {
            ad_count: Some(ad_count),
            ..AdDensityCalculationResult::default()
        };

        if !has_intersecting_ad {
            result.ad_density_by_height = Some(0);
            result.ad_density_by_area = Some(0);
            return result;
        }

        let mut horizontal_segment_length_tracker =
            BoundedSegmentLength::new(bounding_rect.x(), bounding_rect.right());

        let mut last_y: Option<i32> = None;
        // `None` is an invalid (overflowed) checked value.
        let mut total_area: Option<i32> = Some(0);
        let mut total_height: Option<i32> = Some(0);
        for rect_event in &self.rect_events {
            let Some(last) = last_y else {
                debug_assert!(rect_event.is_bottom);
                horizontal_segment_length_tracker.add_segment(
                    rect_event.rect_id,
                    rect_event.rect.x(),
                    rect_event.rect.right(),
                );
                last_y = Some(rect_event.rect.bottom());
                // For first iteration, the current_area is 0 so we skip this
                // iteration.
                continue;
            };

            let current_y = rect_event.y();
            debug_assert!(current_y <= last);

            // If the segment length value is invalid, skip this ad density
            // calculation.
            let Some(horizontal_segment_length) = horizontal_segment_length_tracker.length() else {
                return result;
            };

            // Check that the segment length multiplied by the height of the
            // block does not overflow an int.
            let vertical_segment_length = calculate_intersected_length(
                current_y,
                last,
                bounding_rect.y(),
                bounding_rect.bottom(),
            );

            let Some(current_area) = horizontal_segment_length.checked_mul(vertical_segment_length)
            else {
                return result;
            };

            total_area = total_area.and_then(|total| total.checked_add(current_area));

            if horizontal_segment_length > 0 {
                total_height =
                    total_height.and_then(|total| total.checked_add(vertical_segment_length));
            }

            // As we are iterating from the bottom of the page to the top, add
            // segments when we see the start (bottom) of a new rect.
            if rect_event.is_bottom {
                horizontal_segment_length_tracker.add_segment(
                    rect_event.rect_id,
                    rect_event.rect.x(),
                    rect_event.rect.right(),
                );
            } else {
                horizontal_segment_length_tracker.remove_segment(rect_event.rect_id);
            }
            last_y = Some(current_y);
        }

        // If the measured height or area is invalid, skip recording this ad
        // density calculation.
        let (Some(total_height), Some(total_area)) = (total_height, total_area) else {
            return result;
        };

        // C++ note: for viewport density we don't care about density by
        // height. Consider having a param which skips the height calculation.
        if let Some(density) = total_height
            .checked_mul(100)
            .and_then(|scaled| scaled.checked_div(bounding_rect.height()))
        {
            result.ad_density_by_height = Some(density);
        }

        // Invalidate the check numeric if the checked area is invalid.
        let bounding_area = bounding_rect.size().get_checked_area().unwrap_or(i32::MAX);
        if let Some(density) = total_area
            .checked_mul(100)
            .and_then(|scaled| scaled.checked_div(bounding_area))
        {
            result.ad_density_by_area = Some(density);
        }

        result
    }
}

#[cfg(test)]
mod tests;
