// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::OverlaySurfaceCandidate`: a quad that may be shown in a hardware
//! overlay plane, and the status of each candidate.

use std::rc::Rc;

use components_viz_s1::shared_image_format::{SharedImageFormat, SinglePlaneFormat};
use third_party_api::skia::Color;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_conversions::to_nearest_rect;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s2::native_pixmap::NativePixmap;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s4::geometry::rrect_f::RRectF;
use ui_gfx_s4::geometry::transform::Transform;
use ui_gfx_s4::overlay_plane_data::OverlayPlaneData;
use ui_gfx_s4::overlay_priority_hint::OverlayPriorityHint;
use ui_gfx_s4::overlay_transform::OverlayTransform;
use ui_gfx_s4::overlay_type::OverlayType;

/// `ui::OverlayStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OverlayStatus {
    /// `OVERLAY_STATUS_PENDING`: not decided yet.
    #[default]
    Pending,
    /// `OVERLAY_STATUS_ABLE`: the candidate can go into an overlay.
    Able,
    /// `OVERLAY_STATUS_NOT`: the candidate cannot go into an overlay.
    Not,
}

/// `OVERLAY_STATUS_LAST`: the last status, which is `OVERLAY_STATUS_NOT`.
pub const OVERLAY_STATUS_LAST: OverlayStatus = OverlayStatus::Not;

/// The transform of a candidate: `std::variant<gfx::OverlayTransform,
/// gfx::Transform>`.
#[derive(Clone, Debug, PartialEq)]
pub enum CandidateTransform {
    /// A transform of the buffer within its bounds.
    Overlay(OverlayTransform),
    /// A transform of the layer during composition.
    Matrix(Transform),
}

/// `ui::OverlaySurfaceCandidate`.
///
/// `native_pixmap` is the `scoped_refptr<gfx::NativePixmap>`, which is `None`
/// when the C++ pointer is null.
#[derive(Clone)]
pub struct OverlaySurfaceCandidate {
    /// Transformation to apply to the layer during composition.
    pub transform: CandidateTransform,
    /// Format of the buffer to composite.
    pub format: SharedImageFormat,
    /// Colour space of the buffer.
    pub color_space: ColorSpace,
    /// Stacking order of the overlay plane relative to the main surface, which
    /// is 0. Signed to allow for underlays.
    pub plane_z_order: i32,
    /// Size of the buffer, in pixels.
    pub buffer_size: Size,
    /// Rectangle on the display to position the overlay to.
    pub display_rect: RectF,
    /// Crop within the buffer to be placed inside `display_rect`.
    pub crop_rect: RectF,
    /// If the quad is clipped, the clip rectangle in the target content space
    /// after composition.
    pub clip_rect: Option<Rect>,
    /// True if the quad does not require blending.
    pub is_opaque: bool,
    /// Opacity of the overlay, independent of the alpha of the buffer.
    pub opacity: f32,
    /// The pixmap of this candidate, if any.
    pub native_pixmap: Option<Rc<dyn NativePixmap<OverlayPlaneData = OverlayPlaneData>>>,
    /// Set by the implementer when this candidate can go into an overlay.
    pub overlay_handled: bool,
    /// True when this candidate requires an overlay for proper display.
    pub requires_overlay: bool,
    /// Hints for overlay prioritization when delegated composition is used.
    pub priority_hint: OverlayPriorityHint,
    /// The rounded corners of the overlay.
    pub rounded_corners: RRectF,
    /// The background colour of the overlay.
    pub background_color: Option<Color>,
    /// The type of the overlay, as proposed by a similarly named strategy.
    pub overlay_type: OverlayType,
}

impl Default for OverlaySurfaceCandidate {
    /// `OverlaySurfaceCandidate()`: the default member values of the C++ class.
    fn default() -> Self {
        Self {
            transform: CandidateTransform::Overlay(OverlayTransform::None),
            format: SinglePlaneFormat::BGRA_8888,
            color_space: ColorSpace::create_srgb(),
            plane_z_order: 0,
            buffer_size: Size::default(),
            display_rect: RectF::default(),
            crop_rect: RectF::default(),
            clip_rect: None,
            is_opaque: false,
            opacity: 1.0,
            native_pixmap: None,
            overlay_handled: false,
            requires_overlay: false,
            priority_hint: OverlayPriorityHint::None,
            rounded_corners: RRectF::default(),
            background_color: None,
            overlay_type: OverlayType::Simple,
        }
    }
}

/// `OverlaySurfaceCandidateList`.
pub type OverlaySurfaceCandidateList = Vec<OverlaySurfaceCandidate>;

/// `OverlayStatusList`.
pub type OverlayStatusList = Vec<OverlayStatus>;

/// One step of a lexicographic comparison: `Some(true)` when the first value
/// is smaller, `Some(false)` when the second is, and `None` when they are
/// equal. The first step that is not `None` decides.
fn step(first_less: bool, second_less: bool) -> Option<bool> {
    if first_less {
        Some(true)
    } else if second_less {
        Some(false)
    } else {
        None
    }
}

impl OverlaySurfaceCandidate {
    /// `operator<`: the order of the candidates. The comparison takes the
    /// plane, the format, the display rectangle rounded to the nearest
    /// integers, the buffer size, the transform, the crop, the opacity and the
    /// overlay type in that order. The colour space takes no part in the
    /// order, as in the C++ comparison. The transform of a matrix counts as the
    /// invalid overlay transform. The clip rectangle, the handled flag, the
    /// pixmap and the matrix of the transform are not compared.
    pub fn is_less_than(&self, other: &Self) -> bool {
        let lrect = to_nearest_rect(&self.display_rect);
        let rrect = to_nearest_rect(&other.display_rect);
        let ltransform = match &self.transform {
            CandidateTransform::Overlay(transform) => *transform as i32,
            CandidateTransform::Matrix(_) => OverlayTransform::Invalid as i32,
        };
        let rtransform = match &other.transform {
            CandidateTransform::Overlay(transform) => *transform as i32,
            CandidateTransform::Matrix(_) => OverlayTransform::Invalid as i32,
        };

        let steps = [
            step(
                self.plane_z_order < other.plane_z_order,
                other.plane_z_order < self.plane_z_order,
            ),
            step(self.format < other.format, other.format < self.format),
            step(lrect < rrect, rrect < lrect),
            step(
                self.buffer_size.width() < other.buffer_size.width(),
                other.buffer_size.width() < self.buffer_size.width(),
            ),
            step(
                self.buffer_size.height() < other.buffer_size.height(),
                other.buffer_size.height() < self.buffer_size.height(),
            ),
            step(ltransform < rtransform, rtransform < ltransform),
            step(
                self.crop_rect < other.crop_rect,
                other.crop_rect < self.crop_rect,
            ),
            step(
                !self.is_opaque && other.is_opaque,
                !other.is_opaque && self.is_opaque,
            ),
            step(self.opacity < other.opacity, other.opacity < self.opacity),
            step(
                (self.overlay_type as i32) < (other.overlay_type as i32),
                (other.overlay_type as i32) < (self.overlay_type as i32),
            ),
        ];
        steps.into_iter().flatten().next().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_have_the_c_values_in_order() {
        assert_eq!(OverlayStatus::default(), OverlayStatus::Pending);
        assert_eq!(OVERLAY_STATUS_LAST, OverlayStatus::Not);
        assert_ne!(OverlayStatus::Able, OverlayStatus::Not);
    }

    #[test]
    fn candidates_order_by_plane_first() {
        let low = OverlaySurfaceCandidate {
            plane_z_order: -1,
            ..OverlaySurfaceCandidate::default()
        };
        let high = OverlaySurfaceCandidate {
            plane_z_order: 1,
            ..OverlaySurfaceCandidate::default()
        };
        assert!(low.is_less_than(&high));
        assert!(!high.is_less_than(&low));
        assert!(!low.is_less_than(&low));
    }

    #[test]
    fn the_colour_space_does_not_decide_the_order() {
        let srgb = OverlaySurfaceCandidate::default();
        let p3 = OverlaySurfaceCandidate {
            color_space: ColorSpace::create_display_p3_d65(),
            ..OverlaySurfaceCandidate::default()
        };
        assert!(!srgb.is_less_than(&p3));
        assert!(!p3.is_less_than(&srgb));
    }

    #[test]
    fn a_matrix_transform_counts_as_the_invalid_transform() {
        let matrix = OverlaySurfaceCandidate {
            transform: CandidateTransform::Matrix(Transform::default()),
            ..OverlaySurfaceCandidate::default()
        };
        let none = OverlaySurfaceCandidate::default();
        // `OverlayTransform::None` is not the invalid transform, so the matrix
        // one compares as smaller only when the invalid value is smaller.
        assert_eq!(
            matrix.is_less_than(&none),
            (OverlayTransform::Invalid as i32) < (OverlayTransform::None as i32)
        );
    }
}
