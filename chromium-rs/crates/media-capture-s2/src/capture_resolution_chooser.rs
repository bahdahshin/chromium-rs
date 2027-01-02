// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/capture_resolution_chooser.{h,cc}`.
//!
//! `VLOG` output is not ported.

use media_base_s8::video_util::{
    pad_to_match_aspect_ratio, scale_size_to_encompass_target, scale_size_to_fit_within_target,
};
use ui_gfx_s1::geometry::size::Size;

/// Each snapped frame size is an integer multiple of this many lines apart.
const SNAPPED_HEIGHT_STEP: i64 = 90;

/// The minimum decrease in area, in percent, between consecutive snapped
/// frame sizes.
const MIN_AREA_DECREASE_PERCENT: i64 = 15;

/// Returns `size`, unless it exceeds `max_size` or is under `min_size`. When
/// the bounds are exceeded, computes a size of similar aspect ratio that is
/// within the bounds.
fn compute_bounded_capture_size(size: Size, min_size: Size, max_size: Size) -> Size {
    if size.width() > max_size.width() || size.height() > max_size.height() {
        let mut result = scale_size_to_fit_within_target(size, max_size);
        result.set_to_max(&min_size);
        result
    } else if size.width() < min_size.width() || size.height() < min_size.height() {
        let mut result = scale_size_to_encompass_target(size, min_size);
        result.set_to_min(&max_size);
        result
    } else {
        size
    }
}

/// `gfx::Size::GetArea()`. An overflow saturates here, where the C++ checks it.
fn area(size: &Size) -> i32 {
    size.get_area().unwrap_or(i32::MAX)
}

/// Returns the area of `size` as an integer that does not overflow.
fn area_wide(size: &Size) -> i64 {
    i64::from(area(size))
}

/// Determines the capture frame resolution from the constraints, the source
/// size and the target area. See the header of the C++ class for the rules.
#[derive(Debug, Clone)]
pub struct CaptureResolutionChooser {
    min_frame_size: Size,
    max_frame_size: Size,
    apply_aspect_ratio_adjustment: bool,
    source_size: Size,
    target_area: i32,
    capture_size: Size,
    snapped_sizes: Vec<Size>,
}

impl Default for CaptureResolutionChooser {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureResolutionChooser {
    /// The default capture size, used until [`Self::set_constraints`] is
    /// called. This is `kDefaultCaptureSize`, which is 640x360.
    pub fn default_capture_size() -> Size {
        Size::new(640, 360)
    }

    /// Creates a chooser. The capture size is the default capture size until
    /// [`Self::set_constraints`] is called.
    pub fn new() -> Self {
        let default_size = Self::default_capture_size();
        Self {
            min_frame_size: default_size,
            max_frame_size: default_size,
            apply_aspect_ratio_adjustment: false,
            source_size: Size::default(),
            target_area: i32::MAX,
            capture_size: default_size,
            snapped_sizes: vec![default_size],
        }
    }

    /// The current capture frame resolution.
    pub fn capture_size(&self) -> &Size {
        &self.capture_size
    }

    /// Sets the range of acceptable capture resolutions, and whether a fixed
    /// aspect ratio is required. When `min_frame_size` equals
    /// `max_frame_size`, the capture resolution stays constant. With a fixed
    /// aspect ratio, the aspect ratio of `max_frame_size` is used.
    pub fn set_constraints(
        &mut self,
        min_frame_size: Size,
        max_frame_size: Size,
        use_fixed_aspect_ratio: bool,
    ) {
        debug_assert!(0 < min_frame_size.width());
        debug_assert!(0 < min_frame_size.height());
        debug_assert!(min_frame_size.width() <= max_frame_size.width());
        debug_assert!(min_frame_size.height() <= max_frame_size.height());
        self.min_frame_size = min_frame_size;
        self.max_frame_size = max_frame_size;
        self.apply_aspect_ratio_adjustment =
            min_frame_size != max_frame_size && use_fixed_aspect_ratio;
        self.update_snapped_frame_sizes();
        self.recompute_capture_size();
    }

    /// The currently set source size.
    pub fn source_size(&self) -> &Size {
        &self.source_size
    }

    /// Updates the capture size after the resolution of the source content
    /// changed.
    pub fn set_source_size(&mut self, source_size: Size) {
        self.source_size = source_size;
        self.update_snapped_frame_sizes();
        self.recompute_capture_size();
    }

    /// Targets a frame area, in terms of [`Size::get_area`]. The initial
    /// target is the largest `i32`, which always targets the source size.
    /// `area` must not be negative.
    pub fn set_target_frame_area(&mut self, area: i32) {
        debug_assert!(area >= 0);
        self.target_area = area;
        self.recompute_capture_size();
    }

    /// Returns the nearest snapped frame size to `area`.
    pub fn find_nearest_frame_size(&self, area: i32) -> Size {
        let target = i64::from(area);
        let p = self.lower_bound(target);
        let sizes = &self.snapped_sizes;
        match (p, sizes.len()) {
            (_, 0) => Self::default_capture_size(),
            (p, n) if p == n => sizes[n - 1],
            (0, _) => sizes[0],
            (p, _) => {
                // The next smaller size could be closer to the target area.
                let q = p - 1;
                let up = area_wide(&sizes[p]) - target;
                let down = target - area_wide(&sizes[q]);
                if up < down {
                    sizes[p]
                } else {
                    sizes[q]
                }
            }
        }
    }

    /// Returns the snapped frame size `num_steps_up` steps larger than `area`.
    pub fn find_larger_frame_size(&self, area: i32, num_steps_up: i32) -> Size {
        debug_assert!(num_steps_up > 0);
        let sizes = &self.snapped_sizes;
        let p = self.upper_bound(i64::from(area));
        // `p` already points one step up.
        let additional_steps_up = usize::try_from(num_steps_up - 1).unwrap_or(0);
        let last = sizes.len().saturating_sub(1);
        match sizes.get(p.saturating_add(additional_steps_up)) {
            Some(size) if sizes.len() - p > additional_steps_up => *size,
            _ => sizes
                .get(last)
                .copied()
                .unwrap_or_else(Self::default_capture_size),
        }
    }

    /// Returns the snapped frame size `num_steps_down` steps smaller than
    /// `area`.
    pub fn find_smaller_frame_size(&self, area: i32, num_steps_down: i32) -> Size {
        debug_assert!(num_steps_down > 0);
        let sizes = &self.snapped_sizes;
        let p = self.lower_bound(i64::from(area));
        match usize::try_from(num_steps_down) {
            Ok(steps) if p >= steps => sizes
                .get(p - steps)
                .copied()
                .unwrap_or_else(Self::default_capture_size),
            _ => sizes
                .first()
                .copied()
                .unwrap_or_else(Self::default_capture_size),
        }
    }

    /// Index of the first snapped size whose area is at least `target`.
    fn lower_bound(&self, target: i64) -> usize {
        self.snapped_sizes
            .partition_point(|s| area_wide(s) < target)
    }

    /// Index of the first snapped size whose area is greater than `target`.
    fn upper_bound(&self, target: i64) -> usize {
        self.snapped_sizes
            .partition_point(|s| area_wide(s) <= target)
    }

    fn recompute_capture_size(&mut self) {
        self.capture_size = self.find_nearest_frame_size(self.target_area);
    }

    /// Recomputes the snapped frame sizes, from the smallest to the largest.
    fn update_snapped_frame_sizes(&mut self) {
        // The largest snapped size, which sets the aspect ratio of all of
        // them. Without a source size, the capture size is used.
        let mut constrained_size = if self.source_size.is_empty() {
            self.capture_size
        } else {
            self.source_size
        };
        let pre_bounded = if self.apply_aspect_ratio_adjustment {
            pad_to_match_aspect_ratio(constrained_size, self.max_frame_size)
        } else {
            constrained_size
        };
        constrained_size =
            compute_bounded_capture_size(pre_bounded, self.min_frame_size, self.max_frame_size);

        // Start with the constrained size, then decrease it in steps. Skip the
        // sizes that do not decrease the area by enough.
        self.snapped_sizes.clear();
        self.snapped_sizes.push(constrained_size);
        let constrained_width = i64::from(constrained_size.width());
        let constrained_height = i64::from(constrained_size.height());
        let min_width = i64::from(self.min_frame_size.width());
        let min_height = i64::from(self.min_frame_size.height());
        let mut last_area = constrained_width * constrained_height;
        let mut height = constrained_height - SNAPPED_HEIGHT_STEP;
        while height >= min_height {
            let width = if constrained_height == 0 {
                0
            } else {
                height * constrained_width / constrained_height
            };
            if width < min_width {
                break;
            }
            let smaller_area = width * height;
            let percent_decrease = if last_area == 0 {
                0
            } else {
                100 * (last_area - smaller_area) / last_area
            };
            if percent_decrease >= MIN_AREA_DECREASE_PERCENT {
                // Sizes here fit in i32, since they are not larger than the
                // constrained size.
                let w = i32::try_from(width).unwrap_or(i32::MAX);
                let h = i32::try_from(height).unwrap_or(i32::MAX);
                self.snapped_sizes.push(Size::new(w, h));
                last_area = smaller_area;
            }
            height -= SNAPPED_HEIGHT_STEP;
        }

        // From the smallest to the largest.
        self.snapped_sizes.reverse();
    }
}
