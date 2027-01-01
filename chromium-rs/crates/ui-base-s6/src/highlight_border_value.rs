// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::decoration::HighlightBorderValue`: the settings of a highlight border
//! drawn around a view, with an inner and an outer ring. Port of
//! `ui/decoration/highlight_border_value.h`.
//!
//! `SkColor` is a 32-bit ARGB value, so it is a `u32` here.

/// `SkColor`: an ARGB colour in 32 bits.
pub type SkColor = u32;

/// How the highlight border sits relative to the content bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InsetsType {
    /// Both the outer and inner rings sit inside the content bounds, overlapping
    /// the outer 2 * `thickness()` of the content.
    #[default]
    NoInsets,
    /// The outer ring sits outside the content bounds and the inner ring sits
    /// inside the content bounds, overlapping the outer `thickness()` of the
    /// content.
    HalfInsets,
    /// Both the outer and inner rings sit outside the content bounds, so there
    /// is no overlap with the content.
    FullInsets,
}

/// `ui::decoration::HighlightBorderValue`. The fields are in the order of the
/// C++ class, and the derived ordering compares them in that order, as the
/// C++ `operator<` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HighlightBorderValue {
    highlight_color: SkColor,
    border_color: SkColor,
    thickness: i32,
    is_pill_shaped: bool,
    insets_type: InsetsType,
}

impl HighlightBorderValue {
    /// `HighlightBorderValue(highlight_color, border_color)` with the defaults:
    /// thickness 1, not pill shaped and no insets.
    pub const fn new(highlight_color: SkColor, border_color: SkColor) -> Self {
        Self::with_options(
            highlight_color,
            border_color,
            1,
            false,
            InsetsType::NoInsets,
        )
    }

    /// The constructor with all the parameters.
    pub const fn with_options(
        highlight_color: SkColor,
        border_color: SkColor,
        thickness: i32,
        is_pill_shaped: bool,
        insets_type: InsetsType,
    ) -> Self {
        Self {
            highlight_color,
            border_color,
            thickness,
            is_pill_shaped,
            insets_type,
        }
    }

    /// Colour of the inner ring.
    pub const fn highlight_color(&self) -> SkColor {
        self.highlight_color
    }

    /// Colour of the outer ring.
    pub const fn border_color(&self) -> SkColor {
        self.border_color
    }

    /// Width of each ring, in physical pixels for stroking and in DIPs for
    /// layout, as in the C++.
    pub const fn thickness(&self) -> i32 {
        self.thickness
    }

    /// Whether the border is pill shaped.
    pub const fn is_pill_shaped(&self) -> bool {
        self.is_pill_shaped
    }

    /// How the border sits relative to the content bounds.
    pub const fn insets_type(&self) -> InsetsType {
        self.insets_type
    }

    /// Total thickness of the rings that sit outside the content bounds.
    pub const fn get_outward_thickness(&self) -> i32 {
        match self.insets_type {
            InsetsType::NoInsets => 0,
            InsetsType::HalfInsets => self.thickness,
            InsetsType::FullInsets => 2 * self.thickness,
        }
    }

    /// Total thickness of the rings that sit inside the content bounds.
    pub const fn get_inward_thickness(&self) -> i32 {
        2 * self.thickness - self.get_outward_thickness()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let value = HighlightBorderValue::new(0xff00_ff00, 0xff00_00ff);
        assert_eq!(value.highlight_color(), 0xff00_ff00);
        assert_eq!(value.border_color(), 0xff00_00ff);
        assert_eq!(value.thickness(), 1);
        assert!(!value.is_pill_shaped());
        assert_eq!(value.insets_type(), InsetsType::NoInsets);
    }

    #[test]
    fn thicknesses_for_each_insets_type() {
        let none = HighlightBorderValue::with_options(1, 2, 3, false, InsetsType::NoInsets);
        assert_eq!(none.get_outward_thickness(), 0);
        assert_eq!(none.get_inward_thickness(), 6);

        let half = HighlightBorderValue::with_options(1, 2, 3, true, InsetsType::HalfInsets);
        assert_eq!(half.get_outward_thickness(), 3);
        assert_eq!(half.get_inward_thickness(), 3);

        let full = HighlightBorderValue::with_options(1, 2, 3, false, InsetsType::FullInsets);
        assert_eq!(full.get_outward_thickness(), 6);
        assert_eq!(full.get_inward_thickness(), 0);
    }

    #[test]
    fn ordering_compares_the_fields_in_order() {
        let a = HighlightBorderValue::new(1, 5);
        let b = HighlightBorderValue::new(2, 0);
        assert!(a < b);
        let c = HighlightBorderValue::with_options(1, 5, 1, true, InsetsType::NoInsets);
        assert!(a < c);
        let d = HighlightBorderValue::with_options(1, 5, 1, false, InsetsType::FullInsets);
        assert!(a < d);
        assert_ne!(a, d);
    }
}
