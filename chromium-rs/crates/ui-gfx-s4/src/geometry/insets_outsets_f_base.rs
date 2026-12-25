// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `InsetsOutsetsFBase<T>::ToString` from
//! `ui/gfx/geometry/insets_outsets_f_base.cc`.
//!
//! The C++ class is a template, and `ui-gfx-s1` ports its members for
//! `InsetsF` and `OutsetsF`. The `ToString` member is written here as a trait,
//! for the two types that the C++ file instantiates.

use ui_gfx_s1::geometry::insets_f::InsetsF;
use ui_gfx_s1::geometry::outsets_f::OutsetsF;
use ui_gfx_s2::printf::format_g;

/// `ToString` of `InsetsOutsetsFBase<T>`.
pub trait InsetsOutsetsFToString {
    /// `x:%g,%g y:%g,%g`, with left and right, then top and bottom.
    fn to_string_cc(&self) -> String;
}

fn format_insets(left: f32, right: f32, top: f32, bottom: f32) -> String {
    format!(
        "x:{},{} y:{},{}",
        format_g(f64::from(left)),
        format_g(f64::from(right)),
        format_g(f64::from(top)),
        format_g(f64::from(bottom))
    )
}

impl InsetsOutsetsFToString for InsetsF {
    fn to_string_cc(&self) -> String {
        format_insets(self.left(), self.right(), self.top(), self.bottom())
    }
}

impl InsetsOutsetsFToString for OutsetsF {
    fn to_string_cc(&self) -> String {
        format_insets(self.left(), self.right(), self.top(), self.bottom())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_lists_left_right_top_bottom() {
        let insets = InsetsF::tlbr(1.0, 2.5, 3.0, 4.0);
        assert_eq!(insets.to_string_cc(), "x:2.5,4 y:1,3");
    }
}
