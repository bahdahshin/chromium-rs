// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/insets.cc`, and the `insets_conversions.cc` functions that
//! it uses. `Insets` is in `ui-gfx-s1`, so its functions are a trait here.

use ui_gfx_s1::geometry::insets_f::{scale_insets, scale_insets_uniform};
use ui_gfx_s1::geometry::{Insets, InsetsF, Outsets, Vector2d};

/// The functions of `insets.cc` on `Insets`.
pub trait InsetsCc {
    /// Conversion from `Insets` to `Outsets` negates all components.
    fn to_outsets(&self) -> Outsets;

    /// Moves the insets by `vector`. See `Insets::offset` in `ui-gfx-s1`.
    fn offset(&mut self, vector: &Vector2d);
}

impl InsetsCc for Insets {
    fn to_outsets(&self) -> Outsets {
        Insets::to_outsets(self)
    }

    fn offset(&mut self, vector: &Vector2d) {
        Insets::offset(self, *vector);
    }
}

/// `ToFlooredInsets` in `insets_conversions.cc`.
pub fn to_floored_insets(insets: &InsetsF) -> Insets {
    Insets::tlbr(
        insets.top().floor() as i32,
        insets.left().floor() as i32,
        insets.bottom().floor() as i32,
        insets.right().floor() as i32,
    )
}

/// `ToCeiledInsets` in `insets_conversions.cc`.
pub fn to_ceiled_insets(insets: &InsetsF) -> Insets {
    Insets::tlbr(
        insets.top().ceil() as i32,
        insets.left().ceil() as i32,
        insets.bottom().ceil() as i32,
        insets.right().ceil() as i32,
    )
}

/// `ToRoundedInsets` in `insets_conversions.cc`.
pub fn to_rounded_insets(insets: &InsetsF) -> Insets {
    Insets::tlbr(
        insets.top().round() as i32,
        insets.left().round() as i32,
        insets.bottom().round() as i32,
        insets.right().round() as i32,
    )
}

/// `insets` scaled and rounded up. A scale of 1 gives `insets` back.
pub fn scale_to_ceiled_insets(insets: &Insets, x_scale: f32, y_scale: f32) -> Insets {
    if x_scale == 1.0 && y_scale == 1.0 {
        return *insets;
    }
    to_ceiled_insets(&scale_insets(InsetsF::from(*insets), x_scale, y_scale))
}

/// [`scale_to_ceiled_insets`] with one scale for both axes.
pub fn scale_to_ceiled_insets_uniform(insets: &Insets, scale: f32) -> Insets {
    if scale == 1.0 {
        return *insets;
    }
    to_ceiled_insets(&scale_insets_uniform(&InsetsF::from(*insets), scale))
}

/// `insets` scaled and rounded down.
pub fn scale_to_floored_insets(insets: &Insets, x_scale: f32, y_scale: f32) -> Insets {
    if x_scale == 1.0 && y_scale == 1.0 {
        return *insets;
    }
    to_floored_insets(&scale_insets(InsetsF::from(*insets), x_scale, y_scale))
}

/// [`scale_to_floored_insets`] with one scale for both axes.
pub fn scale_to_floored_insets_uniform(insets: &Insets, scale: f32) -> Insets {
    if scale == 1.0 {
        return *insets;
    }
    to_floored_insets(&scale_insets_uniform(&InsetsF::from(*insets), scale))
}

/// `insets` scaled and rounded to the nearest integer.
pub fn scale_to_rounded_insets(insets: &Insets, x_scale: f32, y_scale: f32) -> Insets {
    if x_scale == 1.0 && y_scale == 1.0 {
        return *insets;
    }
    to_rounded_insets(&scale_insets(InsetsF::from(*insets), x_scale, y_scale))
}

/// [`scale_to_rounded_insets`] with one scale for both axes.
pub fn scale_to_rounded_insets_uniform(insets: &Insets, scale: f32) -> Insets {
    if scale == 1.0 {
        return *insets;
    }
    to_rounded_insets(&scale_insets_uniform(&InsetsF::from(*insets), scale))
}
