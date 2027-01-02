// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/frame/frame_visual_properties_mojom_traits.cc`.
//!
//! The `Read` of `StructTraits<FrameVisualPropertiesDataView,
//! FrameVisualProperties>`. The generated data view is not in `chromium-mojom`,
//! so [`FrameVisualPropertiesDataView`] has the reads and getters that the C++
//! calls. The getters of `frame_visual_properties_mojom_traits.h` are in
//! `third-party-blink-s6`.

use components_viz_s2::local_surface_id::LocalSurfaceId;
use third_party_blink_s6::frame_visual_properties::FrameVisualProperties;
use ui_base_s1::screen_infos::ScreenInfos;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// The reading side of `blink::mojom::FrameVisualPropertiesDataView`.
///
/// Each `read_*` method reads a field into `out` and returns whether the
/// field was read, as the generated `ReadX(&out)` does.
pub trait FrameVisualPropertiesDataView {
    /// `ReadScreenInfos`.
    fn read_screen_infos(&mut self, out: &mut ScreenInfos) -> bool;
    /// `ReadMinSizeForAutoResize`.
    fn read_min_size_for_auto_resize(&mut self, out: &mut Size) -> bool;
    /// `ReadMaxSizeForAutoResize`.
    fn read_max_size_for_auto_resize(&mut self, out: &mut Size) -> bool;
    /// `ReadVisibleViewportSize`.
    fn read_visible_viewport_size(&mut self, out: &mut Size) -> bool;
    /// `ReadCompositorViewport`.
    fn read_compositor_viewport(&mut self, out: &mut Rect) -> bool;
    /// `ReadRectInLocalRoot`.
    fn read_rect_in_local_root(&mut self, out: &mut Rect) -> bool;
    /// `ReadLocalFrameSize`.
    fn read_local_frame_size(&mut self, out: &mut Size) -> bool;
    /// `ReadRootWidgetViewportSegments`.
    fn read_root_widget_viewport_segments(&mut self, out: &mut Vec<Rect>) -> bool;
    /// `ReadLocalSurfaceId`.
    fn read_local_surface_id(&mut self, out: &mut LocalSurfaceId) -> bool;

    /// `auto_resize_enabled()`.
    fn auto_resize_enabled(&self) -> bool;
    /// `zoom_level()`.
    fn zoom_level(&self) -> f64;
    /// `css_zoom_factor()`.
    fn css_zoom_factor(&self) -> f64;
    /// `page_scale_factor()`, a `float`.
    fn page_scale_factor(&self) -> f32;
    /// `compositing_scale_factor()`, a `float`.
    fn compositing_scale_factor(&self) -> f32;
    /// `cursor_accessibility_scale_factor()`, a `float`.
    fn cursor_accessibility_scale_factor(&self) -> f32;
    /// `is_pinch_gesture_active()`.
    fn is_pinch_gesture_active(&self) -> bool;
}

/// `StructTraits<FrameVisualPropertiesDataView, FrameVisualProperties>::Read`.
///
/// The fields are read in the order of the C++. The scale factors are then
/// checked: the page and compositing scales must be greater than 0, and the
/// cursor accessibility scale must be at least 1. A NaN fails none of these
/// checks, as in the C++ comparisons. On failure the read returns `false`, and
/// the fields read before it stay in `out`.
pub fn read(
    data: &mut impl FrameVisualPropertiesDataView,
    out: &mut FrameVisualProperties,
) -> bool {
    if !data.read_screen_infos(&mut out.screen_infos)
        || !data.read_min_size_for_auto_resize(&mut out.min_size_for_auto_resize)
        || !data.read_max_size_for_auto_resize(&mut out.max_size_for_auto_resize)
        || !data.read_visible_viewport_size(&mut out.visible_viewport_size)
        || !data.read_compositor_viewport(&mut out.compositor_viewport)
        || !data.read_rect_in_local_root(&mut out.rect_in_local_root)
        || !data.read_local_frame_size(&mut out.local_frame_size)
        || !data.read_root_widget_viewport_segments(&mut out.root_widget_viewport_segments)
        || !data.read_local_surface_id(&mut out.local_surface_id)
        || data.page_scale_factor() <= 0.0
        || data.compositing_scale_factor() <= 0.0
        || data.cursor_accessibility_scale_factor() < 1.0
    {
        return false;
    }
    out.auto_resize_enabled = data.auto_resize_enabled();
    out.zoom_level = data.zoom_level();
    out.css_zoom_factor = data.css_zoom_factor();
    out.page_scale_factor = data.page_scale_factor();
    out.compositing_scale_factor = data.compositing_scale_factor();
    out.cursor_accessibility_scale_factor = data.cursor_accessibility_scale_factor();
    out.is_pinch_gesture_active = data.is_pinch_gesture_active();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data view with fixed scale factors. Every read succeeds and writes a
    /// value that the tests can find.
    struct FakeView {
        page_scale_factor: f32,
        compositing_scale_factor: f32,
        cursor_accessibility_scale_factor: f32,
        fail_reads: bool,
    }

    impl Default for FakeView {
        fn default() -> Self {
            Self {
                page_scale_factor: 2.5,
                compositing_scale_factor: 1.5,
                cursor_accessibility_scale_factor: 1.25,
                fail_reads: false,
            }
        }
    }

    impl FrameVisualPropertiesDataView for FakeView {
        fn read_screen_infos(&mut self, out: &mut ScreenInfos) -> bool {
            *out = ScreenInfos::default();
            !self.fail_reads
        }
        fn read_min_size_for_auto_resize(&mut self, out: &mut Size) -> bool {
            *out = Size::new(10, 20);
            !self.fail_reads
        }
        fn read_max_size_for_auto_resize(&mut self, out: &mut Size) -> bool {
            *out = Size::new(30, 40);
            !self.fail_reads
        }
        fn read_visible_viewport_size(&mut self, out: &mut Size) -> bool {
            *out = Size::new(800, 600);
            !self.fail_reads
        }
        fn read_compositor_viewport(&mut self, out: &mut Rect) -> bool {
            *out = Rect::from_xywh(1, 2, 3, 4);
            !self.fail_reads
        }
        fn read_rect_in_local_root(&mut self, out: &mut Rect) -> bool {
            *out = Rect::from_xywh(5, 6, 7, 8);
            !self.fail_reads
        }
        fn read_local_frame_size(&mut self, out: &mut Size) -> bool {
            *out = Size::new(900, 700);
            !self.fail_reads
        }
        fn read_root_widget_viewport_segments(&mut self, out: &mut Vec<Rect>) -> bool {
            *out = vec![Rect::from_xywh(0, 0, 1, 1)];
            !self.fail_reads
        }
        fn read_local_surface_id(&mut self, _out: &mut LocalSurfaceId) -> bool {
            !self.fail_reads
        }
        fn auto_resize_enabled(&self) -> bool {
            true
        }
        fn zoom_level(&self) -> f64 {
            1.75
        }
        fn css_zoom_factor(&self) -> f64 {
            0.5
        }
        fn page_scale_factor(&self) -> f32 {
            self.page_scale_factor
        }
        fn compositing_scale_factor(&self) -> f32 {
            self.compositing_scale_factor
        }
        fn cursor_accessibility_scale_factor(&self) -> f32 {
            self.cursor_accessibility_scale_factor
        }
        fn is_pinch_gesture_active(&self) -> bool {
            true
        }
    }

    #[test]
    fn read_copies_every_field() {
        let mut view = FakeView::default();
        let mut out = FrameVisualProperties::default();
        assert!(read(&mut view, &mut out));
        assert_eq!(Size::new(10, 20), out.min_size_for_auto_resize);
        assert_eq!(Size::new(30, 40), out.max_size_for_auto_resize);
        assert_eq!(Size::new(800, 600), out.visible_viewport_size);
        assert_eq!(Rect::from_xywh(1, 2, 3, 4), out.compositor_viewport);
        assert_eq!(Rect::from_xywh(5, 6, 7, 8), out.rect_in_local_root);
        assert_eq!(Size::new(900, 700), out.local_frame_size);
        assert_eq!(
            vec![Rect::from_xywh(0, 0, 1, 1)],
            out.root_widget_viewport_segments
        );
        assert!(out.auto_resize_enabled);
        assert_eq!(1.75, out.zoom_level);
        assert_eq!(0.5, out.css_zoom_factor);
        assert_eq!(2.5, out.page_scale_factor);
        assert_eq!(1.5, out.compositing_scale_factor);
        assert_eq!(1.25, out.cursor_accessibility_scale_factor);
        assert!(out.is_pinch_gesture_active);
    }

    #[test]
    fn a_failed_field_read_fails_the_whole_read() {
        let mut view = FakeView {
            fail_reads: true,
            ..Default::default()
        };
        let mut out = FrameVisualProperties::default();
        assert!(!read(&mut view, &mut out));
    }

    #[test]
    fn scale_factors_are_checked() {
        let mut out = FrameVisualProperties::default();

        let mut view = FakeView {
            page_scale_factor: 0.0,
            ..Default::default()
        };
        assert!(!read(&mut view, &mut out));

        let mut view = FakeView {
            compositing_scale_factor: -1.0,
            ..Default::default()
        };
        assert!(!read(&mut view, &mut out));

        let mut view = FakeView {
            cursor_accessibility_scale_factor: 0.5,
            ..Default::default()
        };
        assert!(!read(&mut view, &mut out));

        // The boundary values pass: the page scale only needs to be above 0,
        // and the cursor accessibility scale may be exactly 1.
        let mut view = FakeView {
            cursor_accessibility_scale_factor: 1.0,
            ..Default::default()
        };
        assert!(read(&mut view, &mut out));
    }
}
