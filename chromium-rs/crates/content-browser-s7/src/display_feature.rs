// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/display_feature.{h,cc}`.

use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::Rect;

/// `DisplayFeature::Orientation`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Vertical,
    Horizontal,
}

/// `DisplayFeature::ParamErrorEnum`. The C++ numbers are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamErrorEnum {
    DisplayFeatureWithZeroScreenSize = 1,
    NegativeDisplayFeatureParams,
    OutsideScreenWidth,
    OutsideScreenHeight,
}

/// `content::DisplayFeature`: a fold or a mask of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplayFeature {
    /// The orientation of the display feature in relation to the screen.
    pub orientation: Orientation,
    /// The offset from the screen origin in either the x (for vertical
    /// orientation) or y (for horizontal orientation) direction.
    pub offset: i32,
    /// The length of the area that is masked. A display feature that only
    /// splits content has a length of 0.
    pub mask_length: i32,
}

impl DisplayFeature {
    /// `ComputeViewportSegments`. Computes the logical segments of the
    /// visible viewport, in DIPs relative to the widget origin.
    pub fn compute_viewport_segments(
        &self,
        visible_viewport_size: &Size,
        root_view_offset_from_origin: i32,
    ) -> Vec<Rect> {
        let mut viewport_segments = Vec::new();
        let mut display_feature_end = self.offset + self.mask_length;
        if self.orientation == Orientation::Vertical {
            // The display feature splits or masks the widget into two
            // side-by-side segments.
            viewport_segments.push(Rect::from_xywh(
                0,
                0,
                self.offset,
                visible_viewport_size.height(),
            ));
            viewport_segments.push(Rect::from_xywh(
                display_feature_end,
                0,
                visible_viewport_size.width() - display_feature_end,
                visible_viewport_size.height(),
            ));
        } else {
            // The display feature splits or masks the widget into two stacked
            // segments. It is offset by the browser controls top height.
            display_feature_end -= root_view_offset_from_origin;
            let final_offset = self.offset - root_view_offset_from_origin;
            if final_offset < 0 || display_feature_end < 0 {
                return viewport_segments;
            }
            viewport_segments.push(Rect::from_xywh(
                0,
                0,
                visible_viewport_size.width(),
                final_offset,
            ));
            viewport_segments.push(Rect::from_xywh(
                0,
                display_feature_end,
                visible_viewport_size.width(),
                visible_viewport_size.height() - display_feature_end,
            ));
        }
        viewport_segments
    }

    /// `DisplayFeature::Create`. Returns the feature, or the error that the C++
    /// code stores in `error`.
    pub fn create(
        orientation: Orientation,
        offset: i32,
        mask_length: i32,
        width: i32,
        height: i32,
    ) -> Result<DisplayFeature, ParamErrorEnum> {
        if width == 0 && height == 0 {
            return Err(ParamErrorEnum::DisplayFeatureWithZeroScreenSize);
        }
        if offset < 0 || mask_length < 0 {
            return Err(ParamErrorEnum::NegativeDisplayFeatureParams);
        }
        if orientation == Orientation::Vertical && offset + mask_length > width {
            return Err(ParamErrorEnum::OutsideScreenWidth);
        }
        if orientation == Orientation::Horizontal && offset + mask_length > height {
            return Err(ParamErrorEnum::OutsideScreenHeight);
        }
        Ok(DisplayFeature {
            orientation,
            offset,
            mask_length,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horizontal_feature_at_200() -> DisplayFeature {
        DisplayFeature::create(Orientation::Horizontal, 200, 0, 400, 400)
            .expect("a feature inside the screen")
    }

    #[test]
    fn viewport_segments_with_empty_top_browser_controls() {
        let mut feature = horizontal_feature_at_200();
        let segments = feature.compute_viewport_segments(&Size::new(400, 400), 0);
        assert_eq!(segments.len(), 2);
        assert_eq!(Rect::from_xywh(0, 0, 400, 200), segments[0]);
        assert_eq!(Rect::from_xywh(0, 200, 400, 200), segments[1]);

        feature.orientation = Orientation::Vertical;
        let segments = feature.compute_viewport_segments(&Size::new(400, 400), 0);
        assert_eq!(Rect::from_xywh(0, 0, 200, 400), segments[0]);
        assert_eq!(Rect::from_xywh(200, 0, 200, 400), segments[1]);
    }

    #[test]
    fn viewport_segments_with_top_browser_controls() {
        let mut feature = horizontal_feature_at_200();
        let segments = feature.compute_viewport_segments(&Size::new(400, 400), 100);
        assert_eq!(segments.len(), 2);
        assert_eq!(Rect::from_xywh(0, 0, 400, 100), segments[0]);
        assert_eq!(Rect::from_xywh(0, 100, 400, 300), segments[1]);

        feature.orientation = Orientation::Vertical;
        let segments = feature.compute_viewport_segments(&Size::new(400, 400), 100);
        assert_eq!(Rect::from_xywh(0, 0, 200, 400), segments[0]);
        assert_eq!(Rect::from_xywh(200, 0, 200, 400), segments[1]);
    }

    #[test]
    fn viewport_segments_with_too_big_browser_controls() {
        let mut feature = horizontal_feature_at_200();
        let segments = feature.compute_viewport_segments(&Size::new(400, 400), 400);
        assert!(segments.is_empty());

        feature.orientation = Orientation::Vertical;
        let segments = feature.compute_viewport_segments(&Size::new(400, 400), 400);
        assert_eq!(Rect::from_xywh(0, 0, 200, 400), segments[0]);
        assert_eq!(Rect::from_xywh(200, 0, 200, 400), segments[1]);
    }
}
