// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/input/scroll_utils.h` and `.cc`.

use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;

/// `kPixelsPerLineStep`.
pub const PIXELS_PER_LINE_STEP: i32 = 40;
/// `kMinFractionToStepWhenSnapPaging`.
pub const MIN_FRACTION_TO_STEP_WHEN_SNAP_PAGING: f32 = 0.4;
/// `kMinFractionToStepWhenPaging`.
pub const MIN_FRACTION_TO_STEP_WHEN_PAGING: f32 = 0.875;
/// `kMaxOverlapBetweenPages` on the systems other than macOS. On macOS the value
/// is 40, which is not ported.
pub const MAX_OVERLAP_BETWEEN_PAGES: i32 = i32::MAX;

/// `std::max` for floats, with the argument order of the C++ template: `b` is
/// returned only if `a < b`.
fn cpp_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `std::min` for floats, with the argument order of the C++ template: `b` is
/// returned only if `b < a`.
fn cpp_min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// `cc::ScrollUtils`.
pub struct ScrollUtils;

impl ScrollUtils {
    /// `ResolveScrollPercentageToPixels`: turns a delta in percent into pixels,
    /// based on the scroller and the viewport. The signs are kept.
    pub fn resolve_scroll_percentage_to_pixels(
        delta: Vector2dF,
        scroller: SizeF,
        viewport: SizeF,
    ) -> Vector2dF {
        // Work with magnitudes, and keep the signs.
        let sign_x = if delta.x().is_sign_negative() {
            -1.0
        } else {
            1.0
        };
        let sign_y = if delta.y().is_sign_negative() {
            -1.0
        } else {
            1.0
        };
        let mut delta_x = delta.x().abs();
        let mut delta_y = delta.y().abs();

        // Resolve and clamp the horizontal scroll.
        if delta_x > 0.0 {
            delta_x = cpp_max(1.0, delta_x * cpp_min(scroller.width(), viewport.width()));
        }
        // Resolve and clamp the vertical scroll.
        if delta_y > 0.0 {
            delta_y = cpp_max(1.0, delta_y * cpp_min(scroller.height(), viewport.height()));
        }
        Vector2dF::new(delta_x.copysign(sign_x), delta_y.copysign(sign_y))
    }

    /// `CalculateMinPageSnap`.
    pub fn calculate_min_page_snap(length: i32) -> i32 {
        let min_page_step = (length as f32 * MIN_FRACTION_TO_STEP_WHEN_SNAP_PAGING) as i32;
        min_page_step.max(1)
    }

    /// `CalculateMaxPageSnap`.
    pub fn calculate_max_page_snap(length: i32) -> i32 {
        length.max(1)
    }

    /// `CalculatePageStep`. The subtraction wraps, as two's complement arithmetic does.
    pub fn calculate_page_step(length: i32) -> i32 {
        let min_page_step = (length as f32 * MIN_FRACTION_TO_STEP_WHEN_PAGING) as i32;
        let page_step = min_page_step.max(length.wrapping_sub(MAX_OVERLAP_BETWEEN_PAGES));
        page_step.max(1)
    }

    /// `CalculateScrollbarThumbLength`: the length of the thumb of a scrollbar.
    /// `total_size` is the size of the scrolled contents, `visible_size` the
    /// visible part of them, and `track_length` the length of the scrollbar.
    pub fn calculate_scrollbar_thumb_length(
        total_size: i32,
        visible_size: i32,
        track_length: i32,
        minimum_thumb_length: i32,
    ) -> i32 {
        let mut proportion = 0.0f32;
        if total_size > 0 {
            proportion = visible_size as f32 / total_size as f32;
        }
        let mut length = (proportion * track_length as f32).round() as i32;
        length = length.max(minimum_thumb_length);
        if length > track_length {
            length = track_length;
        }
        length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_steps() {
        assert_eq!(ScrollUtils::calculate_min_page_snap(100), 40);
        assert_eq!(ScrollUtils::calculate_min_page_snap(0), 1);
        assert_eq!(ScrollUtils::calculate_max_page_snap(-5), 1);
        assert_eq!(ScrollUtils::calculate_max_page_snap(500), 500);
        assert_eq!(ScrollUtils::calculate_page_step(100), 87);
        assert_eq!(ScrollUtils::calculate_page_step(1), 1);
    }

    #[test]
    fn thumb_length_is_proportional_and_clamped() {
        assert_eq!(
            ScrollUtils::calculate_scrollbar_thumb_length(1000, 500, 200, 10),
            100
        );
        assert_eq!(
            ScrollUtils::calculate_scrollbar_thumb_length(1000, 1, 200, 10),
            10
        );
        assert_eq!(
            ScrollUtils::calculate_scrollbar_thumb_length(1000, 2000, 200, 10),
            200
        );
        assert_eq!(
            ScrollUtils::calculate_scrollbar_thumb_length(0, 500, 200, 10),
            10
        );
    }

    #[test]
    fn percentage_resolves_to_pixels_and_keeps_signs() {
        let scroller = SizeF::new(800.0, 600.0);
        let viewport = SizeF::new(400.0, 300.0);
        let resolved = ScrollUtils::resolve_scroll_percentage_to_pixels(
            Vector2dF::new(-0.5, 0.25),
            scroller,
            viewport,
        );
        assert_eq!(resolved.x(), -200.0);
        assert_eq!(resolved.y(), 75.0);
        // A tiny delta is at least one pixel.
        let tiny = ScrollUtils::resolve_scroll_percentage_to_pixels(
            Vector2dF::new(0.001, 0.0),
            scroller,
            viewport,
        );
        assert_eq!(tiny.x(), 1.0);
        assert_eq!(tiny.y(), 0.0);
    }
}
