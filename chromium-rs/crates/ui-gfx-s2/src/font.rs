// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/font.h` and `font.cc`.
//!
//! `Font` wraps a platform font. The platform fonts (`PlatformFont` in
//! `ui/gfx/platform_font.h`) are not in this slice, so the caller supplies
//! them with the [`PlatformFont`] and [`PlatformFontFactory`] traits.

use std::fmt;

use crate::font_render_params::FontRenderParams;
use std::rc::Rc;

/// The font style bits, `Font::FontStyle`. They combine with `|`.
pub mod font_style {
    pub const NORMAL: i32 = 0b0;
    pub const ITALIC: i32 = 0b1;
    pub const STRIKE_THROUGH: i32 = 0b10;
    pub const UNDERLINE: i32 = 0b100;
}

/// The standard font weights, `Font::Weight`. The values match
/// <https://msdn.microsoft.com/en-us/library/system.windows.fontweights(v=vs.110).aspx>.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Weight {
    Invalid = -1,
    Thin = 100,
    ExtraLight = 200,
    Light = 300,
    Normal = 400,
    Medium = 500,
    SemiBold = 600,
    Bold = 700,
    ExtraBold = 800,
    Black = 900,
}

/// `operator<<` for `Font::Weight`: the integer value.
impl fmt::Display for Weight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", *self as i32)
    }
}

/// The platform font that a [`Font`] wraps. `PlatformFont` in
/// `ui/gfx/platform_font.h` is an interface, so the platform supplies it.
pub trait PlatformFont {
    /// Returns a font derived from this one, with `size_delta` pixels added to
    /// the size, and the given style and weight.
    fn derive_font(&self, size_delta: i32, style: i32, weight: Weight) -> Font;
    /// The vertical pixels for the characters, which may include leading.
    fn get_height(&self) -> i32;
    /// The baseline, or ascent.
    fn get_baseline(&self) -> i32;
    fn get_cap_height(&self) -> i32;
    /// The expected width in pixels of `length` characters.
    fn get_expected_text_width(&self, length: i32) -> i32;
    fn get_style(&self) -> i32;
    /// The font name as it was asked for.
    fn get_font_name(&self) -> &str;
    /// The name of the font that was used.
    fn get_actual_font_name(&self) -> String;
    fn get_actual_font_names(&self) -> Vec<String>;
    fn get_font_size(&self) -> i32;
    fn get_weight(&self) -> Weight;
    /// `PlatformFont::GetFontRenderParams`: the parameters that this font is
    /// rendered with.
    fn get_font_render_params(&self) -> &FontRenderParams;
}

/// Makes platform fonts. `PlatformFont::CreateDefault` and
/// `PlatformFont::CreateFromNameAndSize` are its two operations.
pub trait PlatformFontFactory {
    /// The default font.
    fn create_default(&self) -> Rc<dyn PlatformFont>;
    /// A font with the given name in UTF-8 and the size in pixels.
    fn create_from_name_and_size(&self, font_name: &str, font_size: i32) -> Rc<dyn PlatformFont>;
}

/// A font. Copies share the platform font, so a copy is cheap.
///
/// ```text
/// Figure of font metrics:
///   +--------+-------------------+------------------+
///   |        |                   | internal leading |
///   |        | ascent (baseline) +------------------+
///   | height |                   | cap height       |
///   |        |-------------------+------------------+
///   |        | descent (height - baseline)          |
///   +--------+--------------------------------------+
/// ```
#[derive(Clone)]
pub struct Font {
    platform_font: Rc<dyn PlatformFont>,
}

impl Font {
    /// `Font::Font()`: the default font of `factory`.
    pub fn new_default(factory: &dyn PlatformFontFactory) -> Self {
        Font {
            platform_font: factory.create_default(),
        }
    }

    /// `Font::Font(PlatformFont*)`: takes ownership of `platform_font`.
    pub fn from_platform_font(platform_font: Rc<dyn PlatformFont>) -> Self {
        Font { platform_font }
    }

    /// `Font::Font(const std::string& font_name, int font_size)`.
    pub fn from_name_and_size(
        factory: &dyn PlatformFontFactory,
        font_name: &str,
        font_size: i32,
    ) -> Self {
        Font {
            platform_font: factory.create_from_name_and_size(font_name, font_size),
        }
    }

    /// A font derived from this one, with `size_delta` pixels added to the size.
    /// `style` is the bit set of [`font_style`].
    pub fn derive(&self, size_delta: i32, style: i32, weight: Weight) -> Font {
        if size_delta == 0 && style == self.get_style() && weight == self.get_weight() {
            return self.clone();
        }
        self.platform_font.derive_font(size_delta, style, weight)
    }

    pub fn get_height(&self) -> i32 {
        self.platform_font.get_height()
    }

    pub fn get_baseline(&self) -> i32 {
        self.platform_font.get_baseline()
    }

    pub fn get_cap_height(&self) -> i32 {
        self.platform_font.get_cap_height()
    }

    pub fn get_expected_text_width(&self, length: i32) -> i32 {
        self.platform_font.get_expected_text_width(length)
    }

    pub fn get_style(&self) -> i32 {
        self.platform_font.get_style()
    }

    /// The font name as it was asked for, without font mapping.
    pub fn get_font_name(&self) -> &str {
        self.platform_font.get_font_name()
    }

    /// The name of the font used after font mapping. For logging or display.
    pub fn get_actual_font_name(&self) -> String {
        self.platform_font.get_actual_font_name()
    }

    pub fn get_actual_font_names(&self) -> Vec<String> {
        self.platform_font.get_actual_font_names()
    }

    pub fn get_font_size(&self) -> i32 {
        self.platform_font.get_font_size()
    }

    pub fn get_weight(&self) -> Weight {
        self.platform_font.get_weight()
    }

    /// `Font::GetFontRenderParams`: the parameters that this font is rendered with.
    pub fn get_font_render_params(&self) -> &FontRenderParams {
        self.platform_font.get_font_render_params()
    }

    /// Raw access to the platform font.
    pub fn platform_font(&self) -> &dyn PlatformFont {
        self.platform_font.as_ref()
    }
}

/// `FontWeightFromInt`: the weight that matches `weight`, or the next bigger
/// one. `Invalid` when there is none.
pub fn font_weight_from_int(weight: i32) -> Weight {
    const WEIGHTS: [Weight; 10] = [
        Weight::Invalid,
        Weight::Thin,
        Weight::ExtraLight,
        Weight::Light,
        Weight::Normal,
        Weight::Medium,
        Weight::SemiBold,
        Weight::Bold,
        Weight::ExtraBold,
        Weight::Black,
    ];
    WEIGHTS
        .iter()
        .copied()
        .find(|candidate| *candidate as i32 >= weight)
        .unwrap_or(Weight::Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Port of `FontTest.WeightConversion` in `font_unittest.cc`. It needs no
    /// platform font.
    #[test]
    fn weight_conversion() {
        let expectations = [
            (-10, Weight::Invalid),
            (-1, Weight::Invalid),
            (0, Weight::Thin),
            (1, Weight::Thin),
            (100, Weight::Thin),
            (350, Weight::Normal),
            (400, Weight::Normal),
            (899, Weight::Black),
            (900, Weight::Black),
            (901, Weight::Invalid),
        ];
        for (weight, expected) in expectations {
            assert_eq!(font_weight_from_int(weight), expected);
        }
    }
}
