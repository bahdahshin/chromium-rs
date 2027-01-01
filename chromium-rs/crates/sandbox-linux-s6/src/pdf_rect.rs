// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_rect.{h,cc}`.
//!
//! A rectangle in PDF units: the origin is at the bottom-left, and the units
//! are points. The fields have the order of PDFium's `FS_RECTF`, so the layout
//! is `#[repr(C)]`.

use std::mem::offset_of;

use ui_gfx_s2::geometry::rect_f::RectF;

/// `std::max(a, b)` of the C++ code: `b` when `a < b`, otherwise `a`. This
/// differs from `f32::max` for NaN and for signed zeros, so it is not used.
fn cpp_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `std::min(a, b)` of the C++ code: `b` when `b < a`, otherwise `a`.
fn cpp_min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// `PdfRect`: a rectangle in PDF space.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PdfRect {
    // Do not change the ordering here, or add new member variables. This is
    // arranged to be the same order as PDFium's FS_RECTF.
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl PdfRect {
    /// `PdfRect(left, bottom, right, top)`.
    #[must_use]
    pub const fn new(left: f32, bottom: f32, right: f32, top: f32) -> Self {
        PdfRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The left edge.
    #[must_use]
    pub const fn left(&self) -> f32 {
        self.left
    }

    /// The bottom edge.
    #[must_use]
    pub const fn bottom(&self) -> f32 {
        self.bottom
    }

    /// The right edge.
    #[must_use]
    pub const fn right(&self) -> f32 {
        self.right
    }

    /// The top edge.
    #[must_use]
    pub const fn top(&self) -> f32 {
        self.top
    }

    /// `writable_left()`: a mutable reference to the left edge, as a pointer
    /// for PDFium's C API.
    pub fn writable_left(&mut self) -> &mut f32 {
        &mut self.left
    }

    /// `writable_bottom()`.
    pub fn writable_bottom(&mut self) -> &mut f32 {
        &mut self.bottom
    }

    /// `writable_right()`.
    pub fn writable_right(&mut self) -> &mut f32 {
        &mut self.right
    }

    /// `writable_top()`.
    pub fn writable_top(&mut self) -> &mut f32 {
        &mut self.top
    }

    /// `width()`: `right - left`.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    /// `height()`: `top - bottom`.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.top - self.bottom
    }

    /// `AsGfxRectF()`: the rectangle in the coordinates of `gfx::RectF`, whose
    /// origin is at the top-left. The `y` of the result is the bottom edge of
    /// this rectangle.
    #[must_use]
    pub fn as_gfx_rect_f(&self) -> RectF {
        RectF::from_xywh(self.left(), self.bottom(), self.width(), self.height())
    }

    /// `Offset(horizontal, vertical)`: moves the rectangle.
    pub fn offset(&mut self, horizontal: f32, vertical: f32) {
        self.left += horizontal;
        self.top += vertical;
        self.right += horizontal;
        self.bottom += vertical;
    }

    /// `IsEmpty()`: whether the width or the height is zero.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.width() == 0.0 || self.height() == 0.0
    }

    /// `Normalize()`: swaps the edges that are in the wrong order.
    pub fn normalize(&mut self) {
        if self.top < self.bottom {
            std::mem::swap(&mut self.top, &mut self.bottom);
        }
        if self.right < self.left {
            std::mem::swap(&mut self.right, &mut self.left);
        }
    }

    /// `Scale(scale_factor)`: multiplies the four edges.
    pub fn scale(&mut self, scale_factor: f32) {
        self.left *= scale_factor;
        self.top *= scale_factor;
        self.right *= scale_factor;
        self.bottom *= scale_factor;
    }

    /// `Intersect(rect)`: the common part of the two rectangles. When either
    /// is empty, or they do not overlap, the result is the default rectangle.
    pub fn intersect(&mut self, rect: &PdfRect) {
        if self.is_empty() || rect.is_empty() {
            *self = PdfRect::default();
            return;
        }
        let max_left = cpp_max(self.left, rect.left());
        let min_top = cpp_min(self.top, rect.top());
        let min_right = cpp_min(self.right, rect.right());
        let max_bottom = cpp_max(self.bottom, rect.bottom());
        if max_left >= min_right || max_bottom >= min_top {
            *self = PdfRect::default();
            return;
        }
        self.left = max_left;
        self.top = min_top;
        self.right = min_right;
        self.bottom = max_bottom;
    }

    /// `Union(rect)`: the smallest rectangle that contains both. An empty
    /// argument leaves this rectangle as it is. An empty rectangle becomes
    /// `rect`.
    pub fn union(&mut self, rect: &PdfRect) {
        if rect.is_empty() {
            return;
        }
        if self.is_empty() {
            *self = *rect;
            return;
        }
        self.left = cpp_min(self.left, rect.left());
        self.top = cpp_max(self.top, rect.top());
        self.right = cpp_max(self.right, rect.right());
        self.bottom = cpp_min(self.bottom, rect.bottom());
    }

    /// `offsetof_left()`: the offset of the left edge in the layout.
    #[must_use]
    pub const fn offsetof_left() -> usize {
        offset_of!(PdfRect, left)
    }

    /// `offsetof_bottom()`.
    #[must_use]
    pub const fn offsetof_bottom() -> usize {
        offset_of!(PdfRect, bottom)
    }

    /// `offsetof_right()`.
    #[must_use]
    pub const fn offsetof_right() -> usize {
        offset_of!(PdfRect, right)
    }

    /// `offsetof_top()`.
    #[must_use]
    pub const fn offsetof_top() -> usize {
        offset_of!(PdfRect, top)
    }
}

impl From<RectF> for PdfRect {
    /// The explicit constructor from `gfx::RectF`. The two rectangles have
    /// their top and bottom flipped: the top of the PDF rectangle is the
    /// bottom of the `gfx::RectF`, and the bottom is its `y`.
    fn from(rect: RectF) -> Self {
        PdfRect {
            left: rect.x(),
            top: rect.bottom(),
            right: rect.right(),
            bottom: rect.y(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_constructor() {
        const RECT: PdfRect = PdfRect::new(0.0, 0.0, 0.0, 0.0);
        let rect = PdfRect::default();
        assert_eq!(rect, RECT);
        assert_eq!(0.0, rect.left());
        assert_eq!(0.0, rect.bottom());
        assert_eq!(0.0, rect.right());
        assert_eq!(0.0, rect.top());
        assert_eq!(0.0, rect.width());
        assert_eq!(0.0, rect.height());
    }

    #[test]
    fn floats_constructor() {
        let rect = PdfRect::new(1.0, 2.0, 3.0, 5.0);
        assert_eq!(1.0, rect.left());
        assert_eq!(2.0, rect.bottom());
        assert_eq!(3.0, rect.right());
        assert_eq!(5.0, rect.top());
        assert_eq!(2.0, rect.width());
        assert_eq!(3.0, rect.height());
    }

    #[test]
    fn gfx_rect_f_constructor() {
        let rect = PdfRect::new(1.0, 2.0, 3.0, 5.0);
        let gfx = rect.as_gfx_rect_f();
        let pdf_rect = PdfRect::from(gfx);
        assert_eq!(rect, pdf_rect);
    }

    #[test]
    fn writable_accessors() {
        let mut rect = PdfRect::default();
        *rect.writable_left() = 5.0;
        *rect.writable_bottom() = 6.0;
        *rect.writable_right() = 7.0;
        *rect.writable_top() = 8.0;
        assert_eq!(5.0, rect.left());
        assert_eq!(6.0, rect.bottom());
        assert_eq!(7.0, rect.right());
        assert_eq!(8.0, rect.top());
    }

    #[test]
    fn layout_matches_fs_rectf() {
        assert_eq!(PdfRect::offsetof_left(), 0);
        assert_eq!(PdfRect::offsetof_top(), 4);
        assert_eq!(PdfRect::offsetof_right(), 8);
        assert_eq!(PdfRect::offsetof_bottom(), 12);
    }

    #[test]
    fn as_gfx_rect_f() {
        let rect = PdfRect::new(1.0, 2.0, 3.0, 5.0);
        let gfx = rect.as_gfx_rect_f();
        assert_eq!(1.0, gfx.x());
        assert_eq!(2.0, gfx.y());
        assert_eq!(3.0, gfx.right());
        // Since gfx::RectF has its origin at the top-left, the bottom is the
        // same as PdfRect's top, and vice-versa.
        assert_eq!(5.0, gfx.bottom());
    }

    #[test]
    fn offset() {
        let mut rect = PdfRect::new(1.0, 2.0, 3.0, 5.0);
        rect.offset(10.0, 20.0);
        assert_eq!(11.0, rect.left());
        assert_eq!(22.0, rect.bottom());
        assert_eq!(13.0, rect.right());
        assert_eq!(25.0, rect.top());
        rect.offset(-5.0, -15.0);
        assert_eq!(6.0, rect.left());
        assert_eq!(7.0, rect.bottom());
        assert_eq!(8.0, rect.right());
        assert_eq!(10.0, rect.top());
        rect.offset(0.0, 0.0);
        assert_eq!(6.0, rect.left());
        assert_eq!(7.0, rect.bottom());
        assert_eq!(8.0, rect.right());
        assert_eq!(10.0, rect.top());
    }

    #[test]
    fn is_empty() {
        let mut rect = PdfRect::new(1.0, 2.0, 3.0, 5.0);
        assert!(!rect.is_empty());
        // Zero width.
        rect = PdfRect::new(1.0, 2.0, 1.0, 5.0);
        assert!(rect.is_empty());
        // Zero height.
        rect = PdfRect::new(1.0, 2.0, 3.0, 2.0);
        assert!(rect.is_empty());
        // Default constructed.
        rect = PdfRect::default();
        assert!(rect.is_empty());
    }

    #[test]
    fn normalize() {
        let mut rect = PdfRect::new(3.0, 4.0, 1.0, 2.0);
        rect.normalize();
        assert_eq!(1.0, rect.left());
        assert_eq!(2.0, rect.bottom());
        assert_eq!(3.0, rect.right());
        assert_eq!(4.0, rect.top());
    }

    #[test]
    fn scale() {
        let mut rect = PdfRect::new(1.0, 2.0, 3.0, 4.0);
        rect.scale(2.0);
        assert_eq!(2.0, rect.left());
        assert_eq!(4.0, rect.bottom());
        assert_eq!(6.0, rect.right());
        assert_eq!(8.0, rect.top());
    }

    #[test]
    fn intersect() {
        let mut rect = PdfRect::new(0.0, 0.0, 2.0, 2.0);
        const RECT: PdfRect = PdfRect::new(1.0, 1.0, 3.0, 3.0);
        rect.intersect(&RECT);
        assert_eq!(1.0, rect.left());
        assert_eq!(1.0, rect.bottom());
        assert_eq!(2.0, rect.right());
        assert_eq!(2.0, rect.top());
    }

    #[test]
    fn intersect_empty() {
        {
            // Both rects empty.
            let mut rect = PdfRect::default();
            rect.intersect(&PdfRect::default());
            assert!(rect.is_empty());
        }
        {
            // First rect empty.
            let mut rect = PdfRect::default();
            const RECT: PdfRect = PdfRect::new(3.0, 3.0, 4.0, 4.0);
            rect.intersect(&RECT);
            assert!(rect.is_empty());
        }
        {
            // Second rect empty.
            let mut rect = PdfRect::new(0.0, 0.0, 2.0, 2.0);
            rect.intersect(&PdfRect::default());
            assert!(rect.is_empty());
        }
    }

    #[test]
    fn intersect_non_overlapping() {
        {
            // Second rect above first.
            let mut rect = PdfRect::new(0.0, 0.0, 2.0, 2.0);
            const RECT: PdfRect = PdfRect::new(0.0, 3.0, 2.0, 4.0);
            rect.intersect(&RECT);
            assert!(rect.is_empty());
        }
        {
            // Second rect right of first.
            let mut rect = PdfRect::new(0.0, 0.0, 2.0, 2.0);
            const RECT: PdfRect = PdfRect::new(3.0, 0.0, 4.0, 2.0);
            rect.intersect(&RECT);
            assert!(rect.is_empty());
        }
        {
            // Second rect above and right of first.
            let mut rect = PdfRect::new(0.0, 0.0, 2.0, 2.0);
            const RECT: PdfRect = PdfRect::new(3.0, 3.0, 4.0, 4.0);
            rect.intersect(&RECT);
            assert!(rect.is_empty());
        }
    }

    #[test]
    fn union() {
        let mut rect = PdfRect::new(0.0, 0.0, 2.0, 2.0);
        const RECT: PdfRect = PdfRect::new(1.0, 1.0, 3.0, 3.0);
        rect.union(&RECT);
        assert_eq!(0.0, rect.left());
        assert_eq!(0.0, rect.bottom());
        assert_eq!(3.0, rect.right());
        assert_eq!(3.0, rect.top());
    }

    #[test]
    fn union_empty() {
        const RECT: PdfRect = PdfRect::new(3.0, 3.0, 4.0, 4.0);
        {
            // Both rects empty.
            let mut rect = PdfRect::default();
            rect.union(&PdfRect::default());
            assert!(rect.is_empty());
        }
        {
            // First rect empty.
            let mut rect = PdfRect::default();
            rect.union(&RECT);
            assert_eq!(RECT.left(), rect.left());
            assert_eq!(RECT.bottom(), rect.bottom());
            assert_eq!(RECT.right(), rect.right());
            assert_eq!(RECT.top(), rect.top());
        }
        {
            // Second rect empty.
            let mut rect = RECT;
            rect.union(&PdfRect::default());
            assert_eq!(RECT.left(), rect.left());
            assert_eq!(RECT.bottom(), rect.bottom());
            assert_eq!(RECT.right(), rect.right());
            assert_eq!(RECT.top(), rect.top());
        }
    }
}
