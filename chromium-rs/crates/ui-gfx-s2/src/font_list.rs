// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/font_list.h`. `FontList` has its implementation in `font_list.cc`,
//! which is not in this slice, so the interface is a trait.
//!
//! The description string has the format `"<FAMILY_LIST>,[STYLES] <SIZE>"`,
//! as in Pango, for example `"Arial, Helvetica, Italic Semi-Bold 14px"`.

use crate::font::{Font, Weight};

/// A list of fonts that share a size and style, with the metrics they have in
/// common.
pub trait FontList {
    /// Parses a description into the families, the style bits, the size in
    /// pixels and the weight. Returns false when the string is not well
    /// formed.
    fn parse_description(
        description: &str,
        families_out: &mut Vec<String>,
        style_out: &mut i32,
        size_pixels_out: &mut i32,
        weight_out: &mut Weight,
    ) -> bool
    where
        Self: Sized;

    /// The font list with the same names but resized and with the given style
    /// and weight. `size_delta` is added to the size in pixels.
    fn derive(&self, size_delta: i32, font_style: i32, weight: Weight) -> Self
    where
        Self: Sized;

    fn derive_with_size_delta(&self, size_delta: i32) -> Self
    where
        Self: Sized;

    fn derive_with_style(&self, font_style: i32) -> Self
    where
        Self: Sized;

    fn derive_with_weight(&self, weight: Weight) -> Self
    where
        Self: Sized;

    /// Shrinks the font size until the list fits within `height` with its cap
    /// height centred vertically.
    fn derive_with_height_upper_bound(&self, height: i32) -> Self
    where
        Self: Sized;

    /// `max(ascent) + max(descent)` of all the fonts.
    fn get_height(&self) -> i32;
    /// `max(baseline)` of all the fonts.
    fn get_baseline(&self) -> i32;
    /// The cap height of the primary font.
    fn get_cap_height(&self) -> i32;
    fn get_expected_text_width(&self, length: i32) -> i32;
    fn get_font_style(&self) -> i32;
    fn get_font_size(&self) -> i32;
    fn get_font_weight(&self) -> Weight;
    fn get_fonts(&self) -> &[Font];
    /// The first font in the list.
    fn get_primary_font(&self) -> &Font;
    /// The first available font name of a comma-separated list, or the first
    /// name when none is available. Empty entries are ignored.
    fn first_available_or_first(font_name_list: &str) -> String
    where
        Self: Sized;
}
