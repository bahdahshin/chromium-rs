// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/frame/frame_visual_properties_mojom_traits.h`.
//!
//! The `StructTraits` getters, which the serializer reads the fields with. The
//! getters of plain fields are the fields of [`FrameVisualProperties`]. The
//! scale factors are checked when they are read (`DCHECK` in C++, so a
//! `debug_assert`) and are widened to the type of the getter.
//!
//! The `Read` of the C++ is defined in `frame_visual_properties_mojom_traits.cc`,
//! which is not in this slice.

use crate::frame_visual_properties::FrameVisualProperties;

/// `StructTraits::page_scale_factor`, which returns a `double`.
pub fn page_scale_factor(r: &FrameVisualProperties) -> f64 {
    debug_assert!(r.page_scale_factor > 0.0);
    f64::from(r.page_scale_factor)
}

/// `StructTraits::compositing_scale_factor`, which returns a `double`.
pub fn compositing_scale_factor(r: &FrameVisualProperties) -> f64 {
    debug_assert!(r.compositing_scale_factor > 0.0);
    f64::from(r.compositing_scale_factor)
}

/// `StructTraits::cursor_accessibility_scale_factor`, which returns a `float`.
pub fn cursor_accessibility_scale_factor(r: &FrameVisualProperties) -> f32 {
    debug_assert!(r.cursor_accessibility_scale_factor >= 1.0);
    r.cursor_accessibility_scale_factor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getters_widen_the_scale_factors() {
        let r = FrameVisualProperties {
            page_scale_factor: 2.5,
            compositing_scale_factor: 0.5,
            cursor_accessibility_scale_factor: 1.25,
            ..Default::default()
        };
        assert_eq!(page_scale_factor(&r), 2.5);
        assert_eq!(compositing_scale_factor(&r), 0.5);
        assert_eq!(cursor_accessibility_scale_factor(&r), 1.25);
    }

    #[test]
    fn defaults_are_the_constructor_defaults() {
        let r = FrameVisualProperties::default();
        assert_eq!(r.zoom_level, 0.0);
        assert_eq!(r.css_zoom_factor, 1.0);
        assert_eq!(page_scale_factor(&r), 1.0);
        assert_eq!(compositing_scale_factor(&r), 1.0);
        assert_eq!(cursor_accessibility_scale_factor(&r), 1.0);
        assert!(!r.auto_resize_enabled);
        assert!(!r.is_pinch_gesture_active);
        assert!(r.root_widget_viewport_segments.is_empty());
    }
}
