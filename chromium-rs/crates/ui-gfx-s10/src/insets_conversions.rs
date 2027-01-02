// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/insets_conversions.h` and `.cc`: the conversions of
//! `InsetsF` to `Insets` that round down, up or to the nearest integer.
//!
//! The conversions are defined in `ui-gfx-s2`, next to the insets they
//! convert. These functions call them, under the names of the C++ functions in
//! Rust style.

use ui_gfx_s1::geometry::{Insets, InsetsF};

/// `ToFlooredInsets`: each side rounded down.
pub fn to_floored_insets(insets: &InsetsF) -> Insets {
    ui_gfx_s2::geometry::insets::to_floored_insets(insets)
}

/// `ToCeiledInsets`: each side rounded up.
pub fn to_ceiled_insets(insets: &InsetsF) -> Insets {
    ui_gfx_s2::geometry::insets::to_ceiled_insets(insets)
}

/// `ToRoundedInsets`: each side rounded to the nearest integer.
pub fn to_rounded_insets(insets: &InsetsF) -> Insets {
    ui_gfx_s2::geometry::insets::to_rounded_insets(insets)
}
