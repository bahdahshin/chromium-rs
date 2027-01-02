// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/mask_filter_info.h` and `.cc`: the rounded-corner bounds,
//! the gradient mask and the clip ID that a layer's mask filter applies.
//!
//! `ApplyTransform` for a `Transform` is not ported, see the row in
//! `PORTED.tsv`: it rounds the matrix and applies it to an `SkRRect`, and
//! `third-party-api` has neither `SkRRect::transform` nor
//! `SkMatrix::normalizePerspective`.
//!
//! The Skia validity check of `SkRRect` is a parameter of
//! `apply_axis_transform`, for the same reason.

use ui_gfx_s2::geometry::RectF;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::rounded_corners_f::RoundedCornersF;
use ui_gfx_s4::geometry::rrect_f::RRectF;
use ui_gfx_s8::linear_gradient::LinearGradient;

/// `gfx::MaskFilterInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaskFilterInfo {
    /// The rounded corner bounds. This also defines the bounds that the mask
    /// filter will be applied to.
    rounded_corner_bounds: RRectF,
    /// Shader based linear gradient mask to be applied to a layer.
    gradient_mask: Option<LinearGradient>,
    /// The clip ID, if one was set.
    clip_id: Option<i32>,
}

impl MaskFilterInfo {
    /// `MaskFilterInfo(const RRectF& rrect)`.
    pub fn new(rrect: RRectF) -> Self {
        Self {
            rounded_corner_bounds: rrect,
            gradient_mask: None,
            clip_id: None,
        }
    }

    /// `MaskFilterInfo(const RRectF& rrect, const LinearGradient& gradient_mask)`.
    pub fn with_gradient(rrect: RRectF, gradient_mask: LinearGradient) -> Self {
        Self {
            rounded_corner_bounds: rrect,
            gradient_mask: Some(gradient_mask),
            clip_id: None,
        }
    }

    /// `MaskFilterInfo(const RectF& bounds, const RoundedCornersF& radii,
    /// const LinearGradient& gradient_mask)`.
    pub fn from_bounds_and_radii(
        bounds: &RectF,
        radii: &RoundedCornersF,
        gradient_mask: LinearGradient,
    ) -> Self {
        Self {
            rounded_corner_bounds: RRectF::from_rect_f_rounded_corners(bounds, radii),
            gradient_mask: Some(gradient_mask),
            clip_id: None,
        }
    }

    /// `bounds()`: the bounds the filter will be applied to.
    pub fn bounds(&self) -> RectF {
        self.rounded_corner_bounds.rect()
    }

    /// `rounded_corner_bounds()`.
    pub fn rounded_corner_bounds(&self) -> &RRectF {
        &self.rounded_corner_bounds
    }

    /// `HasRoundedCorners()`.
    pub fn has_rounded_corners(&self) -> bool {
        self.rounded_corner_bounds.has_rounded_corners()
    }

    /// `gradient_mask()`.
    pub fn gradient_mask(&self) -> Option<&LinearGradient> {
        self.gradient_mask.as_ref()
    }

    /// `HasGradientMask()`: true when there are bounds and the gradient is not
    /// empty.
    pub fn has_gradient_mask(&self) -> bool {
        if self.rounded_corner_bounds.is_empty() {
            return false;
        }
        matches!(&self.gradient_mask, Some(gradient) if !gradient.is_empty())
    }

    /// `set_clip_id`.
    pub fn set_clip_id(&mut self, clip_id: i32) {
        self.clip_id = Some(clip_id);
    }

    /// `clip_id()`.
    pub fn clip_id(&self) -> Option<i32> {
        self.clip_id
    }

    /// `IsEmpty()`: true when there are no rounded corner bounds.
    pub fn is_empty(&self) -> bool {
        self.rounded_corner_bounds.is_empty()
    }

    /// `ApplyTransform(const AxisTransform2d&)`: scales and offsets the bounds.
    /// The bounds become empty when the result is not a valid rounded rect.
    ///
    /// `is_valid` is `SkRRect(bounds).isValid()` of Skia, which is a third-party
    /// library that the crate does not have. The caller supplies it.
    pub fn apply_axis_transform(
        &mut self,
        transform: &AxisTransform2d,
        is_valid: impl Fn(&RRectF) -> bool,
    ) {
        if self.rounded_corner_bounds.is_empty() {
            return;
        }
        let scale = transform.scale();
        self.rounded_corner_bounds.scale_xy(scale.x(), scale.y());
        self.rounded_corner_bounds
            .offset_vector(transform.translation());
        if !is_valid(&self.rounded_corner_bounds) {
            self.rounded_corner_bounds = RRectF::default();
            return;
        }
        if let Some(gradient) = self.gradient_mask.as_mut() {
            if !gradient.is_empty() {
                gradient.apply_axis_transform(transform);
            }
        }
    }

    /// `ToString()`: `MaskFilterInfo{<bounds>, gradient_mask=<gradient>,
    /// clip_id=<id>}`, where the gradient and the clip ID appear only when set.
    pub fn to_string_cc(&self) -> String {
        let mut result = format!(
            "MaskFilterInfo{{{}",
            self.rounded_corner_bounds.to_string_cc()
        );
        if let Some(gradient) = &self.gradient_mask {
            result += &format!(", gradient_mask={}", gradient.to_string_cc());
        }
        if let Some(clip_id) = self.clip_id {
            result += &format!(", clip_id={clip_id}");
        }
        result += "}";
        result
    }
}
