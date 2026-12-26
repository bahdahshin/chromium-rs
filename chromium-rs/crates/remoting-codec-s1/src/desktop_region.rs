// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `webrtc::DesktopRegion` and of `webrtc::DesktopRect` that the
//! codec ports use. webrtc is not ported, so the rectangles are the plain
//! structs of `chromium-mojom`, and the region is a canonical list of rows.
//!
//! A region is kept as rows of disjoint spans. Two rows are merged when they
//! touch and have the same spans, and spans that touch are merged too. Two
//! regions cover the same pixels exactly when their rows are equal, which is
//! how [`DesktopRegion::equals`] works.

use chromium_mojom::remoting::host::mojom::webrtc_types::{
    DesktopRect, DesktopSize, DesktopVector,
};
use remoting_base_s3::util::desktop_rect_make_ltrb;

/// `webrtc::DesktopRect::is_empty()`: the rect has no area.
pub fn rect_is_empty(rect: &DesktopRect) -> bool {
    rect.left >= rect.right || rect.top >= rect.bottom
}

/// `webrtc::DesktopRect::width()`.
pub fn rect_width(rect: &DesktopRect) -> i32 {
    rect.right.wrapping_sub(rect.left)
}

/// `webrtc::DesktopRect::height()`.
pub fn rect_height(rect: &DesktopRect) -> i32 {
    rect.bottom.wrapping_sub(rect.top)
}

/// `webrtc::DesktopRect::MakeSize()`: the rect at the origin with `size`.
pub fn rect_make_size(size: &DesktopSize) -> DesktopRect {
    desktop_rect_make_ltrb(0, 0, size.width, size.height)
}

/// `webrtc::DesktopRect::MakeWH()`.
pub fn rect_make_wh(width: i32, height: i32) -> DesktopRect {
    desktop_rect_make_ltrb(0, 0, width, height)
}

/// `webrtc::DesktopRect::top_left()`.
pub fn rect_top_left(rect: &DesktopRect) -> DesktopVector {
    DesktopVector {
        x: rect.left,
        y: rect.top,
    }
}

/// `webrtc::DesktopRect::UnionWith()`. An empty `bound` takes `rect`, and an
/// empty `rect` leaves `bound` as it is.
pub fn rect_union_with(bound: &mut DesktopRect, rect: &DesktopRect) {
    if rect_is_empty(bound) {
        *bound = rect.clone();
    } else if !rect_is_empty(rect) {
        bound.left = bound.left.min(rect.left);
        bound.top = bound.top.min(rect.top);
        bound.right = bound.right.max(rect.right);
        bound.bottom = bound.bottom.max(rect.bottom);
    }
}

/// `webrtc::DesktopRect::ContainsRect()`: whether `inner` lies inside `outer`.
pub fn rect_contains_rect(outer: &DesktopRect, inner: &DesktopRect) -> bool {
    outer.left <= inner.left
        && inner.right <= outer.right
        && outer.top <= inner.top
        && inner.bottom <= outer.bottom
}

/// `webrtc::DesktopRect::equals()`.
pub fn rect_equals(a: &DesktopRect, b: &DesktopRect) -> bool {
    a == b
}

/// One row of the region: the band `[top, bottom)` with its spans, each span
/// being `[left, right)` and sorted, disjoint and not touching the next.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    top: i32,
    bottom: i32,
    spans: Vec<(i32, i32)>,
}

/// `webrtc::DesktopRegion`: a set of pixels, stored as a canonical list of rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopRegion {
    rows: Vec<Row>,
}

impl DesktopRegion {
    /// `webrtc::DesktopRegion()`: an empty region.
    pub fn new() -> Self {
        Self::default()
    }

    /// `webrtc::DesktopRegion(const DesktopRect&)`: a region with one rect.
    pub fn from_rect(rect: &DesktopRect) -> Self {
        let mut region = Self::new();
        region.add_rect(rect);
        region
    }

    /// `webrtc::DesktopRegion::is_empty()`.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// `webrtc::DesktopRegion::IntersectWith()`: keeps only the pixels that are also in
    /// `rect`.
    pub fn intersect_with_rect(&mut self, rect: &DesktopRect) {
        let kept: Vec<DesktopRect> = self
            .iter()
            .filter_map(|r| {
                let left = r.left.max(rect.left);
                let top = r.top.max(rect.top);
                let right = r.right.min(rect.right);
                let bottom = r.bottom.min(rect.bottom);
                (left < right && top < bottom)
                    .then(|| desktop_rect_make_ltrb(left, top, right, bottom))
            })
            .collect();
        *self = Self::from_rects(&kept);
    }

    /// `webrtc::DesktopRegion::AddRect()`: adds the pixels of `rect`. An empty
    /// rect adds nothing.
    pub fn add_rect(&mut self, rect: &DesktopRect) {
        if rect_is_empty(rect) {
            return;
        }
        let mut rects: Vec<DesktopRect> = self.iter().collect();
        rects.push(rect.clone());
        *self = Self::from_rects(&rects);
    }

    /// `webrtc::DesktopRegion::Equals()`: whether both regions cover the same
    /// pixels.
    pub fn equals(&self, other: &DesktopRegion) -> bool {
        self == other
    }

    /// Visits the rectangles in the order of `webrtc::DesktopRegion::Iterator`:
    /// row by row from the top, and from the left within a row. Each rect is
    /// disjoint from the others.
    pub fn iter(&self) -> impl Iterator<Item = DesktopRect> + '_ {
        self.rows.iter().flat_map(|row| {
            row.spans
                .iter()
                .map(move |&(left, right)| desktop_rect_make_ltrb(left, row.top, right, row.bottom))
        })
    }

    /// Builds the canonical rows of the union of `rects`.
    fn from_rects(rects: &[DesktopRect]) -> Self {
        let mut ys: Vec<i32> = rects
            .iter()
            .filter(|r| !rect_is_empty(r))
            .flat_map(|r| [r.top, r.bottom])
            .collect();
        ys.sort_unstable();
        ys.dedup();

        let mut rows: Vec<Row> = Vec::new();
        for band in ys.windows(2) {
            let (y0, y1) = (band[0], band[1]);
            let mut xs: Vec<(i32, i32)> = rects
                .iter()
                .filter(|r| !rect_is_empty(r) && r.top <= y0 && y1 <= r.bottom)
                .map(|r| (r.left, r.right))
                .collect();
            xs.sort_unstable();
            let mut spans: Vec<(i32, i32)> = Vec::new();
            for (left, right) in xs {
                match spans.last_mut() {
                    Some(last) if left <= last.1 => last.1 = last.1.max(right),
                    _ => spans.push((left, right)),
                }
            }
            if spans.is_empty() {
                continue;
            }
            match rows.last_mut() {
                Some(prev) if prev.bottom == y0 && prev.spans == spans => prev.bottom = y1,
                _ => rows.push(Row {
                    top: y0,
                    bottom: y1,
                    spans,
                }),
            }
        }
        Self { rows }
    }
}

/// Returns the parts of `rect` that are not in `hole`, as disjoint rects.
pub fn subtract_rect(rect: &DesktopRect, hole: &DesktopRect) -> Vec<DesktopRect> {
    if rect_is_empty(rect) {
        return Vec::new();
    }
    let top = rect.top.max(hole.top);
    let bottom = rect.bottom.min(hole.bottom);
    let left = rect.left.max(hole.left);
    let right = rect.right.min(hole.right);
    if rect_is_empty(hole) || left >= right || top >= bottom {
        return vec![rect.clone()];
    }
    let mut pieces = Vec::new();
    if rect.top < top {
        pieces.push(desktop_rect_make_ltrb(rect.left, rect.top, rect.right, top));
    }
    if bottom < rect.bottom {
        pieces.push(desktop_rect_make_ltrb(
            rect.left,
            bottom,
            rect.right,
            rect.bottom,
        ));
    }
    if rect.left < left {
        pieces.push(desktop_rect_make_ltrb(rect.left, top, left, bottom));
    }
    if right < rect.right {
        pieces.push(desktop_rect_make_ltrb(right, top, rect.right, bottom));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_rect_adds_nothing() {
        let mut region = DesktopRegion::new();
        region.add_rect(&desktop_rect_make_ltrb(3, 3, 3, 9));
        assert!(region.is_empty());
    }

    #[test]
    fn touching_rows_with_the_same_span_merge() {
        let mut region = DesktopRegion::new();
        region.add_rect(&desktop_rect_make_ltrb(0, 4, 16, 12));
        region.add_rect(&desktop_rect_make_ltrb(0, 12, 16, 14));
        let rects: Vec<DesktopRect> = region.iter().collect();
        assert_eq!(rects, vec![desktop_rect_make_ltrb(0, 4, 16, 14)]);
    }

    #[test]
    fn overlapping_rects_cover_the_union_once() {
        let mut region = DesktopRegion::new();
        region.add_rect(&desktop_rect_make_ltrb(0, 0, 10, 10));
        region.add_rect(&desktop_rect_make_ltrb(5, 5, 15, 15));
        let area: i64 = region
            .iter()
            .map(|r| i64::from(rect_width(&r)) * i64::from(rect_height(&r)))
            .sum();
        assert_eq!(area, 100 + 100 - 25);
        assert!(
            !region.equals(&DesktopRegion::from_rect(&desktop_rect_make_ltrb(
                0, 0, 10, 10
            )))
        );
    }

    #[test]
    fn subtract_returns_disjoint_pieces() {
        let rect = desktop_rect_make_ltrb(0, 0, 10, 10);
        let hole = desktop_rect_make_ltrb(4, 4, 6, 6);
        let pieces = subtract_rect(&rect, &hole);
        let area: i32 = pieces.iter().map(|r| rect_width(r) * rect_height(r)).sum();
        assert_eq!(area, 100 - 4);
    }
}
