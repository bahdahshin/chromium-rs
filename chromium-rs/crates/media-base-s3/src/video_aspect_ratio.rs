// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_aspect_ratio.h` and `video_aspect_ratio.cc`.

use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// The kind of an aspect ratio: the shape of a pixel, or of the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AspectRatioType {
    Display,
    Pixel,
}

/// `media::VideoAspectRatio`.
#[derive(Clone, Copy, Debug)]
pub struct VideoAspectRatio {
    kind: AspectRatioType,
    aspect_ratio: f64,
}

impl Default for VideoAspectRatio {
    /// A default-constructed aspect ratio is not valid.
    fn default() -> Self {
        Self {
            kind: AspectRatioType::Display,
            aspect_ratio: 0.0,
        }
    }
}

impl VideoAspectRatio {
    /// `VideoAspectRatio::PAR`: a pixel aspect ratio (PAR). `width` and
    /// `height` describe the shape of a pixel.
    pub fn par(width: i32, height: i32) -> Self {
        Self::new_typed(AspectRatioType::Pixel, width, height)
    }

    /// `VideoAspectRatio::DAR`: a display aspect ratio (DAR). `width` and
    /// `height` describe the shape of the rendered picture.
    pub fn dar(width: i32, height: i32) -> Self {
        Self::new_typed(AspectRatioType::Display, width, height)
    }

    /// `VideoAspectRatio(Type, int width, int height)`.
    fn new_typed(kind: AspectRatioType, width: i32, height: i32) -> Self {
        let aspect_ratio = if height != 0 {
            f64::from(width) / f64::from(height)
        } else {
            0.0
        };
        Self { kind, aspect_ratio }
    }

    /// `VideoAspectRatio(const gfx::Rect& visible_rect, const gfx::Size&
    /// natural_size)`: the pixel aspect ratio of a frame with a known natural
    /// size.
    pub fn from_natural_size(visible_rect: &Rect, natural_size: &Size) -> Self {
        // The size of a pixel is (natural_width / visible_width) by
        // (natural_height / visible_height). Both are multiplied by
        // (visible_width * visible_height) to avoid division. The cast
        // comes before the multiply, to avoid overflow.
        let w = f64::from(visible_rect.height()) * f64::from(natural_size.width());
        let h = f64::from(visible_rect.width()) * f64::from(natural_size.height());
        Self {
            kind: AspectRatioType::Pixel,
            aspect_ratio: if h != 0.0 { w / h } else { 0.0 },
        }
    }

    /// `VideoAspectRatio::IsValid`: finite and positive. A default-constructed
    /// aspect ratio is not valid.
    pub fn is_valid(&self) -> bool {
        self.aspect_ratio.is_finite() && self.aspect_ratio > 0.0
    }

    /// `VideoAspectRatio::GetNaturalSize`: the expected display size for a
    /// visible rectangle. Returns the size of `visible_rect` when the ratio is
    /// not valid, or when the result does not fit in an `i32`.
    pub fn get_natural_size(&self, visible_rect: &Rect) -> Size {
        if !self.is_valid() || visible_rect.is_empty() {
            return *visible_rect.size();
        }
        // Cast up front to simplify the expressions. Some aspect ratios give
        // sizes that exceed i32::MAX.
        let mut w = f64::from(visible_rect.width());
        let mut h = f64::from(visible_rect.height());
        match self.kind {
            AspectRatioType::Display => {
                if self.aspect_ratio >= w / h {
                    // The display aspect is wider: grow the width.
                    w = h * self.aspect_ratio;
                } else {
                    // The display aspect is narrower: grow the height.
                    h = w / self.aspect_ratio;
                }
            }
            AspectRatioType::Pixel => {
                if self.aspect_ratio >= 1.0 {
                    // Wide pixels: grow the width.
                    w *= self.aspect_ratio;
                } else {
                    // Narrow pixels: grow the height.
                    h /= self.aspect_ratio;
                }
            }
        }
        // A valid natural size is at least 1 after rounding, and fits in an
        // i32.
        w = w.round();
        h = h.round();
        let max = f64::from(i32::MAX);
        if w < 1.0 || w > max || h < 1.0 || h > max {
            return *visible_rect.size();
        }
        Size::new(w as i32, h as i32)
    }
}

/// `VideoAspectRatio::operator==`. Two invalid ratios are equal to each
/// other, whatever their kind.
impl PartialEq for VideoAspectRatio {
    fn eq(&self, other: &Self) -> bool {
        if !self.is_valid() || !other.is_valid() {
            return self.is_valid() == other.is_valid();
        }
        self.kind == other.kind && self.aspect_ratio == other.aspect_ratio
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_4_3() -> Rect {
        Rect::from_xywh(0, 0, 4, 3)
    }

    fn rect_16_9() -> Rect {
        Rect::from_xywh(0, 0, 16, 9)
    }

    #[test]
    fn default_construction() {
        let aspect_ratio = VideoAspectRatio::default();
        assert!(!aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(16, 9)
        );
    }

    #[test]
    fn from_natural_size() {
        let aspect_ratio = VideoAspectRatio::from_natural_size(&rect_16_9(), &Size::new(16, 9));
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(16, 9)
        );

        let aspect_ratio = VideoAspectRatio::from_natural_size(&rect_4_3(), &Size::new(16, 9));
        assert!(aspect_ratio.is_valid());
        assert_eq!(aspect_ratio.get_natural_size(&rect_4_3()), Size::new(5, 3));

        let aspect_ratio = VideoAspectRatio::from_natural_size(&rect_16_9(), &Size::new(4, 3));
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(16, 12)
        );
    }

    #[test]
    fn pixel() {
        let aspect_ratio = VideoAspectRatio::par(1, 1);
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(16, 9)
        );

        let aspect_ratio = VideoAspectRatio::par(1, 2);
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(16, 18)
        );

        let aspect_ratio = VideoAspectRatio::par(2, 1);
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(32, 9)
        );
    }

    #[test]
    fn display() {
        let aspect_ratio = VideoAspectRatio::dar(1, 1);
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(16, 16)
        );

        let aspect_ratio = VideoAspectRatio::dar(1, 2);
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(16, 32)
        );

        let aspect_ratio = VideoAspectRatio::dar(2, 1);
        assert!(aspect_ratio.is_valid());
        assert_eq!(
            aspect_ratio.get_natural_size(&rect_16_9()),
            Size::new(18, 9)
        );
    }

    #[test]
    fn zero_height_is_invalid() {
        assert!(!VideoAspectRatio::dar(4, 0).is_valid());
        assert!(!VideoAspectRatio::par(0, 3).is_valid());
        assert_eq!(VideoAspectRatio::dar(4, 0), VideoAspectRatio::default());
    }
}
