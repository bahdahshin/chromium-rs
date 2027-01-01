// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/exo/wayland/wayland_positioner.h` and
//! `wayland_positioner.cc`.
//!
//! The xdg-shell constants are typed from the protocol. The protocol XML is not
//! in the source tree, so they were not compared with a header.

use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::geometry::vector2d::Vector2d;
use ui_gfx_s2::geometry::rect::Rect;

/// `XDG_POSITIONER_ANCHOR_*` and `XDG_POSITIONER_GRAVITY_*`.
pub const XDG_POSITIONER_ANCHOR_NONE: u32 = 0;
pub const XDG_POSITIONER_ANCHOR_TOP: u32 = 1;
pub const XDG_POSITIONER_ANCHOR_BOTTOM: u32 = 2;
pub const XDG_POSITIONER_ANCHOR_LEFT: u32 = 3;
pub const XDG_POSITIONER_ANCHOR_RIGHT: u32 = 4;
pub const XDG_POSITIONER_ANCHOR_TOP_LEFT: u32 = 5;
pub const XDG_POSITIONER_ANCHOR_BOTTOM_LEFT: u32 = 6;
pub const XDG_POSITIONER_ANCHOR_TOP_RIGHT: u32 = 7;
pub const XDG_POSITIONER_ANCHOR_BOTTOM_RIGHT: u32 = 8;
pub const XDG_POSITIONER_GRAVITY_NONE: u32 = 0;
pub const XDG_POSITIONER_GRAVITY_TOP: u32 = 1;
pub const XDG_POSITIONER_GRAVITY_BOTTOM: u32 = 2;
pub const XDG_POSITIONER_GRAVITY_LEFT: u32 = 3;
pub const XDG_POSITIONER_GRAVITY_RIGHT: u32 = 4;
pub const XDG_POSITIONER_GRAVITY_TOP_LEFT: u32 = 5;
pub const XDG_POSITIONER_GRAVITY_BOTTOM_LEFT: u32 = 6;
pub const XDG_POSITIONER_GRAVITY_TOP_RIGHT: u32 = 7;
pub const XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT: u32 = 8;

/// `XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_*`: bits of the adjustment field.
pub const XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE: u32 = 0;
pub const XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_X: u32 = 1;
pub const XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_Y: u32 = 2;
pub const XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_X: u32 = 4;
pub const XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_Y: u32 = 8;
pub const XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_X: u32 = 16;
pub const XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_Y: u32 = 32;

/// `WaylandPositioner::Direction`: the one-dimensional projection of the
/// anchor and the gravity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Direction {
    Negative = -1,
    Neutral = 0,
    Positive = 1,
}

/// `WaylandPositioner::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaylandPositionerResult {
    pub origin: Point,
    pub size: Size,
}

/// `exo::wayland::WaylandPositioner`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaylandPositioner {
    size: Size,
    anchor_rect: Rect,
    anchor_x: Direction,
    anchor_y: Direction,
    gravity_x: Direction,
    gravity_y: Direction,
    adjustment: u32,
    offset: Vector2d,
}

impl Default for WaylandPositioner {
    fn default() -> Self {
        Self {
            size: Size::default(),
            anchor_rect: Rect::default(),
            anchor_x: Direction::Neutral,
            anchor_y: Direction::Neutral,
            gravity_x: Direction::Neutral,
            gravity_y: Direction::Neutral,
            adjustment: XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE,
            offset: Vector2d::default(),
        }
    }
}

impl WaylandPositioner {
    /// `WaylandPositioner()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `CalculateBounds(work_area)`: the origin and size of the window.
    pub fn calculate_bounds(&self, work_area: &Rect) -> WaylandPositionerResult {
        let anchor_x = self.anchor_x;
        let anchor_y = self.anchor_y;
        let gravity_x = self.gravity_x;
        let gravity_y = self.gravity_y;

        let adjustments_x = mask_to_constraint_adjustment(
            self.adjustment,
            XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_X,
            XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_X,
            XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_X,
        );
        let adjustments_y = mask_to_constraint_adjustment(
            self.adjustment,
            XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_Y,
            XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_Y,
            XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_Y,
        );

        let offset_x = self.offset.x();
        let offset_y = self.offset.y();

        // Exo may prefer some adjustments over others when the orthogonal
        // anchor and gravity would mean the slide can occlude the anchor rect,
        // unless it already is occluded. This is best effort.
        let x_occluded = !(anchor_x == gravity_x && anchor_x != Direction::Neutral);
        let y_occluded = !(anchor_y == gravity_y && anchor_y != Direction::Neutral);
        let avoid_y_occlusion = x_occluded && !y_occluded;
        let avoid_x_occlusion = y_occluded && !x_occluded;

        let (x, _) = determine_best_constraint_adjustment(
            Range1D {
                start: work_area.x(),
                end: work_area.right(),
            },
            Range1D {
                start: self.anchor_rect.x(),
                end: self.anchor_rect.right(),
            },
            self.size.width() as u32,
            offset_x,
            anchor_x,
            gravity_x,
            adjustments_x,
            avoid_x_occlusion,
        );
        let (y, _) = determine_best_constraint_adjustment(
            Range1D {
                start: work_area.y(),
                end: work_area.bottom(),
            },
            Range1D {
                start: self.anchor_rect.y(),
                end: self.anchor_rect.bottom(),
            },
            self.size.height() as u32,
            offset_y,
            anchor_y,
            gravity_y,
            adjustments_y,
            avoid_y_occlusion,
        );

        let origin = Point::new(x.start, y.start);
        let size = Size::new(
            x.end.wrapping_sub(x.start).max(1),
            y.end.wrapping_sub(y.start).max(1),
        );
        WaylandPositionerResult { origin, size }
    }

    /// `SetSize(size)`.
    pub fn set_size(&mut self, size: Size) {
        self.size = size;
    }

    /// `SetAnchorRect(anchor_rect)`.
    pub fn set_anchor_rect(&mut self, anchor_rect: Rect) {
        self.anchor_rect = anchor_rect;
    }

    /// `SetAnchor(anchor)`.
    pub fn set_anchor(&mut self, anchor: u32) {
        let (x, y) = decompose_anchor(anchor);
        self.anchor_x = x;
        self.anchor_y = y;
    }

    /// `SetGravity(gravity)`.
    pub fn set_gravity(&mut self, gravity: u32) {
        let (x, y) = decompose_gravity(gravity);
        self.gravity_x = x;
        self.gravity_y = y;
    }

    /// `SetAdjustment(adjustment)`.
    pub fn set_adjustment(&mut self, adjustment: u32) {
        self.adjustment = adjustment;
    }

    /// `SetOffset(offset)`.
    pub fn set_offset(&mut self, offset: Vector2d) {
        self.offset = offset;
    }
}

/// `DecomposeAnchor`. Unknown values give `None`, as the C++ `default` does.
fn decompose_anchor(anchor: u32) -> (Direction, Direction) {
    use Direction::{Negative as N, Neutral as Z, Positive as P};
    match anchor {
        XDG_POSITIONER_ANCHOR_TOP => (Z, N),
        XDG_POSITIONER_ANCHOR_BOTTOM => (Z, P),
        XDG_POSITIONER_ANCHOR_LEFT => (N, Z),
        XDG_POSITIONER_ANCHOR_RIGHT => (P, Z),
        XDG_POSITIONER_ANCHOR_TOP_LEFT => (N, N),
        XDG_POSITIONER_ANCHOR_BOTTOM_LEFT => (N, P),
        XDG_POSITIONER_ANCHOR_TOP_RIGHT => (P, N),
        XDG_POSITIONER_ANCHOR_BOTTOM_RIGHT => (P, P),
        _ => (Z, Z),
    }
}

/// `DecomposeGravity`. Unknown values give `None`, as the C++ `default` does.
fn decompose_gravity(gravity: u32) -> (Direction, Direction) {
    use Direction::{Negative as N, Neutral as Z, Positive as P};
    match gravity {
        XDG_POSITIONER_GRAVITY_TOP => (Z, N),
        XDG_POSITIONER_GRAVITY_BOTTOM => (Z, P),
        XDG_POSITIONER_GRAVITY_LEFT => (N, Z),
        XDG_POSITIONER_GRAVITY_RIGHT => (P, Z),
        XDG_POSITIONER_GRAVITY_TOP_LEFT => (N, N),
        XDG_POSITIONER_GRAVITY_BOTTOM_LEFT => (N, P),
        XDG_POSITIONER_GRAVITY_TOP_RIGHT => (P, N),
        XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT => (P, P),
        _ => (Z, Z),
    }
}

/// `Flip`: the opposite direction.
fn flip(direction: Direction) -> Direction {
    match direction {
        Direction::Negative => Direction::Positive,
        Direction::Neutral => Direction::Neutral,
        Direction::Positive => Direction::Negative,
    }
}

/// `ConstraintAdjustment`: which adjustments may be used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ConstraintAdjustment {
    flip: bool,
    slide: bool,
    resize: bool,
}

impl ConstraintAdjustment {
    fn allows_all(self) -> bool {
        self.flip && self.slide && self.resize
    }
}

fn mask_to_constraint_adjustment(
    field: u32,
    flip_mask: u32,
    slide_mask: u32,
    resize_mask: u32,
) -> ConstraintAdjustment {
    ConstraintAdjustment {
        flip: field & flip_mask != 0,
        slide: field & slide_mask != 0,
        resize: field & resize_mask != 0,
    }
}

/// `Range1D`: a closed-open interval on one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range1D {
    start: i32,
    end: i32,
}

impl Range1D {
    fn get_transpose(self, offset: i32) -> Range1D {
        Range1D {
            start: self.start.wrapping_add(offset),
            end: self.end.wrapping_add(offset),
        }
    }

    /// `std::midpoint` of two integers: it rounds towards `start`.
    fn center(self) -> i32 {
        let start = i64::from(self.start);
        let end = i64::from(self.end);
        (start + (end - start) / 2) as i32
    }
}

/// `Calculate`: the interval of the window for one set of adjustments.
fn calculate(
    adjustments: ConstraintAdjustment,
    work_size: i32,
    anchor_range: Range1D,
    size: u32,
    offset: i32,
    anchor: Direction,
    gravity: Direction,
) -> Range1D {
    if adjustments.flip {
        return calculate(
            ConstraintAdjustment {
                flip: false,
                slide: adjustments.slide,
                resize: adjustments.resize,
            },
            work_size,
            anchor_range,
            size,
            offset.wrapping_neg(),
            flip(anchor),
            flip(gravity),
        );
    }

    if adjustments.resize {
        let unresized = calculate(
            ConstraintAdjustment {
                flip: false,
                slide: adjustments.slide,
                resize: false,
            },
            work_size,
            anchor_range,
            size,
            offset,
            anchor,
            gravity,
        );
        return Range1D {
            start: unresized.start.max(0),
            end: unresized.end.min(work_size),
        };
    }

    if adjustments.slide {
        // Either the slide unconstrains the window, or the window is constrained
        // in the positive direction.
        let mut unslid = calculate(
            ConstraintAdjustment::default(),
            work_size,
            anchor_range,
            size,
            offset,
            anchor,
            gravity,
        );
        if unslid.end > work_size {
            unslid = unslid.get_transpose(work_size.wrapping_sub(unslid.end));
        }
        if unslid.start < 0 {
            return unslid.get_transpose(unslid.start.wrapping_neg());
        }
        return unslid;
    }

    let mut start = offset;
    start = start.wrapping_add(match anchor {
        Direction::Negative => anchor_range.start,
        Direction::Neutral => anchor_range.center(),
        Direction::Positive => anchor_range.end,
    });
    match gravity {
        // The C++ subtracts an unsigned size, so the arithmetic wraps.
        Direction::Negative => start = (start as u32).wrapping_sub(size) as i32,
        Direction::Neutral => start = (start as u32).wrapping_sub(size / 2) as i32,
        Direction::Positive => {}
    }
    Range1D {
        start,
        end: (start as u32).wrapping_add(size) as i32,
    }
}

/// `IntermediateAdjustmentResult::Stats`.
#[derive(Clone, Copy, Debug)]
struct Stats {
    preferred: bool,
    constrained: bool,
    visibility: i32,
}

/// `DetermineBestConstraintAdjustment`: the adjustment that shows the most of
/// the window, preferring flip, then slide, then resize.
#[allow(clippy::too_many_arguments)]
fn determine_best_constraint_adjustment(
    work_area: Range1D,
    anchor_range: Range1D,
    size: u32,
    offset: i32,
    anchor: Direction,
    gravity: Direction,
    valid_adjustments: ConstraintAdjustment,
    avoid_occlusion: bool,
) -> (Range1D, ConstraintAdjustment) {
    if work_area.start != 0 {
        let shift = work_area.start.wrapping_neg();
        let (shifted, adjustment) = determine_best_constraint_adjustment(
            work_area.get_transpose(shift),
            anchor_range.get_transpose(shift),
            size,
            offset,
            anchor,
            gravity,
            valid_adjustments,
            avoid_occlusion,
        );
        return (shifted.get_transpose(shift.wrapping_neg()), adjustment);
    }

    // The preference is the order of the stats, then flip > slide > resize.
    let mut best_stats = Stats {
        preferred: false,
        constrained: true,
        visibility: 0,
    };
    let mut best_position = Range1D { start: 0, end: 0 };
    let mut best_adjustment = ConstraintAdjustment::default();
    let mut found_solution = false;
    for adjustment_bit_field in 0u32..8 {
        let adjustment = mask_to_constraint_adjustment(adjustment_bit_field, 1, 2, 4);
        if (adjustment.flip && !valid_adjustments.flip)
            || (adjustment.slide && !valid_adjustments.slide)
            || (adjustment.resize && !valid_adjustments.resize)
        {
            continue;
        }

        // Sliding can occlude the parent menu, so that option is used only when
        // no better option is acceptable.
        let possible_occlusion = avoid_occlusion && adjustment.slide;

        let position = calculate(
            adjustment,
            work_area.end,
            anchor_range,
            size,
            offset,
            anchor,
            gravity,
        );
        let constrained = position.start < 0 || position.end > work_area.end;
        let visibility = (work_area
            .end
            .min(position.end)
            .wrapping_sub(position.start.max(0)))
        .wrapping_abs();
        let preferred = !possible_occlusion && !constrained;

        let is_better = if preferred {
            // Always choose a preferred adjustment if the best is not preferred.
            !best_stats.preferred || visibility > best_stats.visibility
        } else {
            !constrained && best_stats.constrained
        };
        if is_better {
            found_solution = true;
            best_stats = Stats {
                preferred,
                constrained,
                visibility,
            };
            best_position = position;
            best_adjustment = adjustment;
        }
    }

    // If no solution can be found, allow all transformations. The default
    // setting is not valid, because it has a 0x0 dimension.
    if !found_solution && !valid_adjustments.allows_all() {
        return determine_best_constraint_adjustment(
            work_area,
            anchor_range,
            size,
            offset,
            anchor,
            gravity,
            ConstraintAdjustment {
                flip: true,
                slide: true,
                resize: true,
            },
            avoid_occlusion,
        );
    }
    debug_assert!(
        found_solution,
        "Computation is returning without a valid solution."
    );
    (best_position, best_adjustment)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `WaylandPositionerTest::TestCaseBuilder`. By default the test cases happen
    /// on a 5x5 grid with an anchor rect at (2,2,1x1).
    struct TestCaseBuilder {
        positioner: WaylandPositioner,
        work_area: Rect,
    }

    impl TestCaseBuilder {
        fn new() -> Self {
            let mut positioner = WaylandPositioner::new();
            positioner.set_anchor_rect(Rect::from_xywh(2, 2, 1, 1));
            Self {
                positioner,
                work_area: Rect::from_xywh(0, 0, 5, 5),
            }
        }

        /// The C++ `SetFlipState` does nothing, and so does this.
        fn set_flip_state(&mut self, _x: bool, _y: bool) -> &mut Self {
            self
        }

        fn set_anchor(&mut self, anchor: u32) -> &mut Self {
            self.positioner.set_anchor(anchor);
            self
        }

        fn set_gravity(&mut self, gravity: u32) -> &mut Self {
            self.positioner.set_gravity(gravity);
            self
        }

        fn set_adjustment(&mut self, adjustment: u32) -> &mut Self {
            self.positioner.set_adjustment(adjustment);
            self
        }

        fn set_anchor_rect(&mut self, x: i32, y: i32, w: i32, h: i32) -> &mut Self {
            self.positioner.set_anchor_rect(Rect::from_xywh(x, y, w, h));
            self
        }

        fn set_work_area(&mut self, rect: Rect) -> &mut Self {
            self.work_area = rect;
            self
        }

        fn set_size(&mut self, w: i32, h: i32) -> &mut Self {
            self.positioner.set_size(Size::new(w, h));
            self
        }

        fn solve(&self) -> WaylandPositionerResult {
            self.positioner.calculate_bounds(&self.work_area)
        }

        fn solve_to_rect(&self) -> Rect {
            let result = self.solve();
            Rect::from_xywh(
                result.origin.x(),
                result.origin.y(),
                result.size.width(),
                result.size.height(),
            )
        }
    }

    #[test]
    fn unconstrained_cases() {
        // No gravity or anchor.
        assert_eq!(
            TestCaseBuilder::new().set_size(1, 1).solve_to_rect(),
            Rect::from_xywh(2, 2, 1, 1)
        );
        // Anchor without gravity.
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(2, 1)
                .set_anchor(XDG_POSITIONER_ANCHOR_RIGHT)
                .solve_to_rect(),
            Rect::from_xywh(2, 2, 2, 1)
        );
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(2, 1)
                .set_anchor(XDG_POSITIONER_ANCHOR_LEFT)
                .solve_to_rect(),
            Rect::from_xywh(1, 2, 2, 1)
        );
        // Gravity without anchor.
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(1, 2)
                .set_anchor_rect(2, 2, 0, 0)
                .set_gravity(XDG_POSITIONER_GRAVITY_TOP)
                .solve_to_rect(),
            Rect::from_xywh(2, 0, 1, 2)
        );
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(1, 2)
                .set_anchor_rect(2, 2, 0, 0)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM)
                .solve_to_rect(),
            Rect::from_xywh(2, 2, 1, 2)
        );
        // Gravity and anchor in the same direction.
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(2, 2)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_LEFT)
                .set_anchor(XDG_POSITIONER_ANCHOR_BOTTOM_LEFT)
                .solve_to_rect(),
            Rect::from_xywh(0, 3, 2, 2)
        );
        // Gravity and anchor in opposing directions.
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(2, 2)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_LEFT)
                .set_anchor(XDG_POSITIONER_ANCHOR_TOP_RIGHT)
                .solve_to_rect(),
            Rect::from_xywh(1, 2, 2, 2)
        );
    }

    #[test]
    fn flip_slide_resize_priority() {
        let mut builder = TestCaseBuilder::new();
        builder
            .set_anchor_rect(4, 4, 0, 0)
            .set_size(2, 2)
            .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)
            .set_anchor(XDG_POSITIONER_ANCHOR_BOTTOM_RIGHT);

        // Flip is enabled, so the result is at 2,2 (flipping a 2-wide square
        // around 4,4).
        assert_eq!(
            builder
                .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE)
                .solve_to_rect(),
            Rect::from_xywh(2, 2, 2, 2)
        );
        // If we cannot flip on an axis, that axis slides to 3 instead.
        assert_eq!(
            builder
                .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_X)
                .solve_to_rect(),
            Rect::from_xywh(3, 2, 2, 2)
        );
        assert_eq!(
            builder
                .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_Y)
                .solve_to_rect(),
            Rect::from_xywh(2, 3, 2, 2)
        );
        // If we cannot flip or slide, we resize.
        assert_eq!(
            builder
                .set_adjustment(
                    XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_X
                        | XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_Y
                )
                .solve_to_rect(),
            Rect::from_xywh(4, 4, 1, 1)
        );
    }

    #[test]
    fn tries_to_maximize_area() {
        // The size is too large to fit where the anchor is.
        let result = TestCaseBuilder::new()
            .set_anchor_rect(2, 4, 0, 0)
            .set_size(4, 10)
            .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)
            .set_anchor(XDG_POSITIONER_ANCHOR_BOTTOM_RIGHT)
            .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE)
            .solve();
        // We can slide to 1 on x, but we must resize on y (after sliding to 0).
        assert_eq!(result.origin, Point::new(1, 0));
        // The x size is preserved, and y shrinks to the work area.
        assert_eq!(result.size, Size::new(4, 5));
    }

    #[test]
    fn propagates_an_initial_flip() {
        let result = TestCaseBuilder::new()
            .set_anchor_rect(3, 1, 0, 0)
            .set_size(2, 2)
            .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)
            .set_anchor(XDG_POSITIONER_ANCHOR_BOTTOM_RIGHT)
            .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE)
            .set_flip_state(true, true)
            .solve();
        // With a propagated flip state, X and Y remain flipped to be positioned
        // by the client.
        assert_eq!(result.origin, Point::new(3, 1));
        assert_eq!(result.size, Size::new(2, 2));
    }

    #[test]
    fn prevents_sliding_that_occludes_anchor_rect() {
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(3, 3)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)
                .set_anchor(XDG_POSITIONER_ANCHOR_BOTTOM_LEFT)
                .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE)
                .solve_to_rect(),
            Rect::from_xywh(2, 3, 3, 2)
        );
        // Here the 4x4 popup does slide, which is allowed because the anchor rect
        // is already occluded.
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(4, 4)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)
                .set_anchor(XDG_POSITIONER_ANCHOR_TOP_LEFT)
                .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE)
                .solve_to_rect(),
            Rect::from_xywh(1, 1, 4, 4)
        );
    }

    #[test]
    fn allows_sliding_that_occludes_when_there_are_no_other_options() {
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(4, 4)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)
                .set_anchor(XDG_POSITIONER_ANCHOR_BOTTOM_LEFT)
                // Disable resizing in both axes, which forces sliding.
                .set_adjustment(
                    !(XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_X
                        | XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_RESIZE_Y)
                )
                .solve_to_rect(),
            Rect::from_xywh(1, 1, 4, 4)
        );
    }

    #[test]
    fn resizable_should_not_be_empty() {
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(3, 3)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM)
                .set_anchor(XDG_POSITIONER_ANCHOR_BOTTOM)
                .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE)
                .set_anchor_rect(1, -10, 4, 4)
                .solve_to_rect(),
            Rect::from_xywh(2, 0, 3, 1)
        );
        assert_eq!(
            TestCaseBuilder::new()
                .set_size(3, 3)
                .set_gravity(XDG_POSITIONER_GRAVITY_RIGHT)
                .set_anchor(XDG_POSITIONER_ANCHOR_RIGHT)
                .set_adjustment(!XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_NONE)
                .set_anchor_rect(-10, 2, 4, 4)
                .solve_to_rect(),
            Rect::from_xywh(0, 2, 1, 3)
        );
    }

    #[test]
    fn allows_additional_adjustments_if_no_solution_can_be_found() {
        assert_eq!(
            TestCaseBuilder::new()
                .set_work_area(Rect::from_xywh(0, 0, 5, 5))
                .set_size(10, 10)
                .set_anchor_rect(0, 0, 0, 0)
                .set_gravity(XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)
                // No solution should forcibly allow resize.
                .set_adjustment(
                    XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_X
                        | XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_Y
                )
                .solve_to_rect(),
            Rect::from_xywh(0, 0, 5, 5)
        );
    }
}
