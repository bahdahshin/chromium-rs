// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/paint_ready_rect.{h,cc}`.

use ui_gfx_s2::geometry::Rect;

/// Stores information about a rectangle that has finished painting. The
/// `PaintManager` will paint it only when everything else on the screen is also
/// ready.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaintReadyRect {
    rect: Rect,
    flush_now: bool,
}

impl PaintReadyRect {
    /// A rectangle that waits until the rest of the plugin viewport is ready
    /// (`flush_now` is false).
    pub fn new(rect: Rect) -> Self {
        Self::with_flush_now(rect, false)
    }

    /// A rectangle with an explicit flush flag.
    pub fn with_flush_now(rect: Rect, flush_now: bool) -> Self {
        Self { rect, flush_now }
    }

    /// The rectangle that has finished painting.
    pub fn rect(&self) -> &Rect {
        &self.rect
    }

    /// Replaces the rectangle.
    pub fn set_rect(&mut self, rect: Rect) {
        self.rect = rect;
    }

    /// Whether to flush to screen immediately; otherwise, when the rest of the
    /// plugin viewport is ready.
    pub fn flush_now(&self) -> bool {
        self.flush_now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_defaults_flush_now_to_false() {
        let r = PaintReadyRect::new(Rect::from_xywh(1, 2, 3, 4));
        assert_eq!(*r.rect(), Rect::from_xywh(1, 2, 3, 4));
        assert!(!r.flush_now());
    }

    #[test]
    fn with_flush_now_keeps_flag_and_set_rect_replaces_rect() {
        let mut r = PaintReadyRect::with_flush_now(Rect::from_xywh(0, 0, 5, 5), true);
        assert!(r.flush_now());
        r.set_rect(Rect::from_xywh(7, 8, 9, 10));
        assert_eq!(*r.rect(), Rect::from_xywh(7, 8, 9, 10));
        assert!(r.flush_now());
    }
}
