// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/wm/workspace/magnetism_matcher.h` and `.cc`.
//!
//! `MagnetismEdgeMatcher` keeps the visible part of one edge of a window as a
//! sorted list of ranges. `MagnetismMatcher` holds one edge matcher per
//! requested edge.

use ui_gfx_s2::geometry::rect::Rect;

/// `MagnetismEdge`. The discriminants are the bits of the edge masks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MagnetismEdge {
    Top = 1 << 0,
    Left = 1 << 1,
    Bottom = 1 << 2,
    Right = 1 << 3,
}

/// `kAllMagnetismEdges`: the bit mask of all four edges.
pub const ALL_MAGNETISM_EDGES: u32 = MagnetismEdge::Top as u32
    | MagnetismEdge::Left as u32
    | MagnetismEdge::Bottom as u32
    | MagnetismEdge::Right as u32;

/// `SecondaryMagnetismEdge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecondaryMagnetismEdge {
    Leading,
    Trailing,
    None,
}

/// `MatchedEdge`: `primary_edge` is relative to the source window, and
/// `secondary_edge` tells whether a second pair of edges should align too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchedEdge {
    pub primary_edge: MagnetismEdge,
    pub secondary_edge: SecondaryMagnetismEdge,
}

/// A visible range of an edge, as (start, end). Sorted like `std::pair<int, int>`.
type Range = (i32, i32);

fn primary_coordinate(bounds: &Rect, edge: MagnetismEdge) -> i32 {
    match edge {
        MagnetismEdge::Top => bounds.y(),
        MagnetismEdge::Left => bounds.x(),
        MagnetismEdge::Bottom => bounds.bottom(),
        MagnetismEdge::Right => bounds.right(),
    }
}

fn flip_edge(edge: MagnetismEdge) -> MagnetismEdge {
    match edge {
        MagnetismEdge::Top => MagnetismEdge::Bottom,
        MagnetismEdge::Bottom => MagnetismEdge::Top,
        MagnetismEdge::Left => MagnetismEdge::Right,
        MagnetismEdge::Right => MagnetismEdge::Left,
    }
}

fn ranges_intersect(r1: Range, r2: Range) -> bool {
    r2.0 < r1.1 && r2.1 > r1.0
}

/// `std::lower_bound` on a list sorted by `Range` ordering.
fn lower_bound(ranges: &[Range], range: Range) -> usize {
    ranges.partition_point(|r| *r < range)
}

/// `std::abs(a - b) <= kMagneticDistance`, computed without overflow.
fn is_close_enough(a: i32, b: i32) -> bool {
    (i64::from(a) - i64::from(b)).abs() <= i64::from(MagnetismMatcher::MAGNETIC_DISTANCE)
}

/// `CanMatchSecondaryEdge`: whether the secondary edge for `primary` is one of
/// the allowed `edges`.
///
/// # Panics
///
/// Panics if `secondary` is `SecondaryMagnetismEdge::None`, like `NOTREACHED()`.
fn can_match_secondary_edge(
    primary: MagnetismEdge,
    secondary: SecondaryMagnetismEdge,
    edges: u32,
) -> bool {
    let secondary_as_magnetism_edge = match primary {
        MagnetismEdge::Top | MagnetismEdge::Bottom => match secondary {
            SecondaryMagnetismEdge::Leading => MagnetismEdge::Left,
            SecondaryMagnetismEdge::Trailing => MagnetismEdge::Right,
            SecondaryMagnetismEdge::None => unreachable!("NOTREACHED"),
        },
        MagnetismEdge::Left | MagnetismEdge::Right => match secondary {
            SecondaryMagnetismEdge::Leading => MagnetismEdge::Top,
            SecondaryMagnetismEdge::Trailing => MagnetismEdge::Bottom,
            SecondaryMagnetismEdge::None => unreachable!("NOTREACHED"),
        },
    };
    (edges & secondary_as_magnetism_edge as u32) != 0
}

/// `MagnetismEdgeMatcher`: matches one edge of a window.
///
/// It keeps the visible ranges of the edge. `should_attach` updates them.
#[derive(Debug)]
pub struct MagnetismEdgeMatcher {
    bounds: Rect,
    edge: MagnetismEdge,
    ranges: Vec<Range>,
}

impl MagnetismEdgeMatcher {
    pub fn new(bounds: Rect, edge: MagnetismEdge) -> Self {
        let ranges = vec![Self::secondary_range_for(edge, &bounds)];
        Self {
            bounds,
            edge,
            ranges,
        }
    }

    pub fn edge(&self) -> MagnetismEdge {
        self.edge
    }

    pub fn bounds(&self) -> &Rect {
        &self.bounds
    }

    /// Returns true if the edge is completely obscured. Then `should_attach`
    /// returns false.
    pub fn is_edge_obscured(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Returns true if the window should attach to `bounds`.
    pub fn should_attach(&mut self, bounds: &Rect) -> bool {
        if self.is_edge_obscured() {
            return false;
        }

        if is_close_enough(
            primary_coordinate(&self.bounds, self.edge),
            primary_coordinate(bounds, flip_edge(self.edge)),
        ) {
            let range = self.secondary_range(bounds);
            let i = lower_bound(&self.ranges, range);
            // Close enough, but only attach if some portion of the edge is visible.
            let before_intersects = i > 0
                && self
                    .ranges
                    .get(i - 1)
                    .is_some_and(|r| ranges_intersect(*r, range));
            let at_intersects = self
                .ranges
                .get(i)
                .is_some_and(|r| ranges_intersect(*r, range));
            if before_intersects || at_intersects {
                return true;
            }
        }
        // NOTE: this checks against the current bounds, we may want to allow some
        // flexibility here.
        let primary_range = self.primary_range(bounds);
        let coordinate = primary_coordinate(&self.bounds, self.edge);
        if primary_range.0 <= coordinate && primary_range.1 >= coordinate {
            self.update_ranges(self.secondary_range(bounds));
        }
        false
    }

    fn primary_range(&self, bounds: &Rect) -> Range {
        match self.edge {
            MagnetismEdge::Top | MagnetismEdge::Bottom => (bounds.y(), bounds.bottom()),
            MagnetismEdge::Left | MagnetismEdge::Right => (bounds.x(), bounds.right()),
        }
    }

    fn secondary_range(&self, bounds: &Rect) -> Range {
        Self::secondary_range_for(self.edge, bounds)
    }

    fn secondary_range_for(edge: MagnetismEdge, bounds: &Rect) -> Range {
        match edge {
            MagnetismEdge::Top | MagnetismEdge::Bottom => (bounds.x(), bounds.right()),
            MagnetismEdge::Left | MagnetismEdge::Right => (bounds.y(), bounds.bottom()),
        }
    }

    /// `UpdateRanges`: removes `range` from the visible ranges.
    fn update_ranges(&mut self, range: Range) {
        let mut it = lower_bound(&self.ranges, range);
        if it > 0
            && self
                .ranges
                .get(it - 1)
                .is_some_and(|r| ranges_intersect(*r, range))
        {
            it -= 1;
        }
        if it == self.ranges.len() {
            return;
        }

        let mut i = it;
        while let Some(current) = self.ranges.get(i).copied() {
            if !ranges_intersect(current, range) {
                break;
            }
            if range.0 <= current.0 && range.1 >= current.1 {
                self.ranges.remove(i);
            } else if range.0 < current.0 {
                debug_assert!(range.1 > current.0);
                if let Some(slot) = self.ranges.get_mut(i) {
                    *slot = (range.1, current.1);
                }
                i += 1;
            } else {
                if let Some(slot) = self.ranges.get_mut(i) {
                    slot.1 = range.0;
                }
                i += 1;
                if current.1 > range.1 {
                    self.ranges.insert(i, (range.1, current.1));
                    i += 1;
                }
            }
        }
    }
}

/// `MagnetismMatcher`: tests whether a window should snap to another window.
///
/// Create it with the bounds of the dragged window, then call `should_attach`
/// for each other window. `are_edges_obscured` tells whether no other window
/// can match.
#[derive(Debug)]
pub struct MagnetismMatcher {
    edges: u32,
    /// The bounds given to `new`. Every edge matcher has the same bounds.
    source_bounds: Rect,
    matchers: Vec<MagnetismEdgeMatcher>,
}

impl MagnetismMatcher {
    /// `kMagneticDistance`.
    pub const MAGNETIC_DISTANCE: i32 = 8;

    /// `edges` is a bit mask of `MagnetismEdge` values to match against.
    pub fn new(bounds: Rect, edges: u32) -> Self {
        let mut matchers = Vec::new();
        for edge in [
            MagnetismEdge::Top,
            MagnetismEdge::Left,
            MagnetismEdge::Bottom,
            MagnetismEdge::Right,
        ] {
            if edges & edge as u32 != 0 {
                matchers.push(MagnetismEdgeMatcher::new(bounds, edge));
            }
        }
        Self {
            edges,
            source_bounds: bounds,
            matchers,
        }
    }

    /// Returns true if `bounds` is close enough to the initial bounds that the
    /// two should attach. In that case `edge` says how they snap together.
    pub fn should_attach(&mut self, bounds: &Rect, edge: &mut MatchedEdge) -> bool {
        for matcher in self.matchers.iter_mut() {
            if matcher.should_attach(bounds) {
                edge.primary_edge = matcher.edge();
                edge.secondary_edge = self.attach_to_secondary_edge(bounds, edge.primary_edge);
                return true;
            }
        }
        false
    }

    /// Returns true if no other matches are possible.
    pub fn are_edges_obscured(&self) -> bool {
        self.matchers.iter().all(|m| m.is_edge_obscured())
    }

    /// `AttachToSecondaryEdge`: returns which secondary edge should snap.
    fn attach_to_secondary_edge(
        &self,
        bounds: &Rect,
        edge: MagnetismEdge,
    ) -> SecondaryMagnetismEdge {
        let src_bounds = &self.source_bounds;
        let edges = self.edges;
        let (leading_matches, trailing_matches) = match edge {
            MagnetismEdge::Left | MagnetismEdge::Right => (
                is_close_enough(bounds.y(), src_bounds.y()),
                is_close_enough(bounds.bottom(), src_bounds.bottom()),
            ),
            MagnetismEdge::Top | MagnetismEdge::Bottom => (
                is_close_enough(bounds.x(), src_bounds.x()),
                is_close_enough(bounds.right(), src_bounds.right()),
            ),
        };
        if can_match_secondary_edge(edge, SecondaryMagnetismEdge::Leading, edges) && leading_matches
        {
            SecondaryMagnetismEdge::Leading
        } else if can_match_secondary_edge(edge, SecondaryMagnetismEdge::Trailing, edges)
            && trailing_matches
        {
            SecondaryMagnetismEdge::Trailing
        } else {
            SecondaryMagnetismEdge::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISTANCE: i32 = MagnetismMatcher::MAGNETIC_DISTANCE;

    fn new_edge() -> MatchedEdge {
        MatchedEdge {
            primary_edge: MagnetismEdge::Top,
            secondary_edge: SecondaryMagnetismEdge::None,
        }
    }

    // Trivial test case verifying assertions on left edge.
    #[test]
    fn trivial_left() {
        let initial_bounds = Rect::from_xywh(20, 10, 50, 60);
        let mut matcher = MagnetismMatcher::new(initial_bounds, ALL_MAGNETISM_EDGES);
        assert!(!matcher.are_edges_obscured());
        let mut edge = new_edge();
        assert!(!matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.x() - DISTANCE - 10,
                initial_bounds.y() - DISTANCE - 10,
                2,
                3
            ),
            &mut edge
        ));
        assert!(!matcher.are_edges_obscured());
        assert!(matcher.should_attach(
            &Rect::from_xywh(initial_bounds.x() - 2, initial_bounds.y(), 1, 1),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Left);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::Leading);

        assert!(matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.x() - 2,
                initial_bounds.y() + DISTANCE + 1,
                1,
                1
            ),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Left);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::None);
    }

    // Trivial test case verifying assertions on bottom edge.
    #[test]
    fn trivial_bottom() {
        let initial_bounds = Rect::from_xywh(20, 10, 50, 60);
        let mut matcher = MagnetismMatcher::new(initial_bounds, ALL_MAGNETISM_EDGES);
        assert!(!matcher.are_edges_obscured());
        let mut edge = new_edge();
        assert!(!matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.x() - DISTANCE - 10,
                initial_bounds.y() - DISTANCE - 10,
                2,
                3
            ),
            &mut edge
        ));
        assert!(!matcher.are_edges_obscured());
        assert!(matcher.should_attach(
            &Rect::from_xywh(initial_bounds.x() - 2, initial_bounds.bottom() + 4, 10, 1),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Bottom);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::Leading);

        assert!(matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.x() + DISTANCE + 1,
                initial_bounds.bottom() + 4,
                10,
                1
            ),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Bottom);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::None);

        assert!(matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.right() - 10 - 1,
                initial_bounds.bottom() + 4,
                10,
                1
            ),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Bottom);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::Trailing);
    }

    // Verifies we don't match an obscured corner.
    #[test]
    fn obscure_leading() {
        let initial_bounds = Rect::from_xywh(20, 10, 150, 160);
        let mut matcher = MagnetismMatcher::new(initial_bounds, ALL_MAGNETISM_EDGES);
        let mut edge = new_edge();
        // Overlap with the upper right corner.
        assert!(!matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.right() - DISTANCE * 2,
                initial_bounds.y() - DISTANCE - 2,
                DISTANCE * 3,
                (DISTANCE + 2) * 2
            ),
            &mut edge
        ));
        assert!(!matcher.are_edges_obscured());
        // Verify doesn't match the following which is obscured by first.
        assert!(!matcher.should_attach(
            &Rect::from_xywh(initial_bounds.right() + 1, initial_bounds.y(), DISTANCE, 5),
            &mut edge
        ));
        // Should match the following which extends into non-overlapping region.
        assert!(matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.right() + 1,
                initial_bounds.y() + DISTANCE + 1,
                DISTANCE,
                15
            ),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Right);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::None);
    }

    // Verifies obscuring one side doesn't obscure the other.
    #[test]
    fn dont_obscure_other_side() {
        let initial_bounds = Rect::from_xywh(20, 10, 150, 160);
        let mut matcher = MagnetismMatcher::new(initial_bounds, ALL_MAGNETISM_EDGES);
        let mut edge = new_edge();
        // Overlap with the left side.
        assert!(!matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.x() - DISTANCE + 1,
                initial_bounds.y() + 2,
                DISTANCE * 2 + 2,
                initial_bounds.height() + DISTANCE * 4
            ),
            &mut edge
        ));
        assert!(!matcher.are_edges_obscured());
        // Should match the right side since it isn't obscured.
        assert!(matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.right() - 1,
                initial_bounds.y() + DISTANCE + 1,
                DISTANCE,
                5
            ),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Right);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::None);
    }

    // Verifies we don't match an obscured center.
    #[test]
    fn obscure_center() {
        let initial_bounds = Rect::from_xywh(20, 10, 150, 160);
        let mut matcher = MagnetismMatcher::new(initial_bounds, ALL_MAGNETISM_EDGES);
        let mut edge = new_edge();
        // Overlap with the center bottom edge.
        assert!(!matcher.should_attach(
            &Rect::from_xywh(
                100,
                initial_bounds.bottom() - DISTANCE - 2,
                20,
                (DISTANCE + 2) * 2
            ),
            &mut edge
        ));
        assert!(!matcher.are_edges_obscured());
        // Verify doesn't match the following which is obscured by first.
        assert!(!matcher.should_attach(
            &Rect::from_xywh(110, initial_bounds.bottom() + 1, 10, 5),
            &mut edge
        ));
        // Should match the following which extends into non-overlapping region.
        assert!(matcher.should_attach(
            &Rect::from_xywh(90, initial_bounds.bottom() + 1, 10, 5),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Bottom);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::None);
    }

    // Verifies we don't match an obscured trailing edge.
    #[test]
    fn obscure_trailing() {
        let initial_bounds = Rect::from_xywh(20, 10, 150, 160);
        let mut matcher = MagnetismMatcher::new(initial_bounds, ALL_MAGNETISM_EDGES);
        let mut edge = new_edge();
        // Overlap with the trailing left edge.
        assert!(!matcher.should_attach(
            &Rect::from_xywh(
                initial_bounds.x() - DISTANCE - 2,
                150,
                (DISTANCE + 2) * 2,
                50
            ),
            &mut edge
        ));
        assert!(!matcher.are_edges_obscured());
        // Verify doesn't match the following which is obscured by first.
        assert!(!matcher.should_attach(
            &Rect::from_xywh(initial_bounds.x() - 4, 160, 3, 20),
            &mut edge
        ));
        // Should match the following which extends into non-overlapping region.
        assert!(matcher.should_attach(
            &Rect::from_xywh(initial_bounds.x() - 4, 140, 3, 20),
            &mut edge
        ));
        assert_eq!(edge.primary_edge, MagnetismEdge::Left);
        assert_eq!(edge.secondary_edge, SecondaryMagnetismEdge::None);
    }
}
