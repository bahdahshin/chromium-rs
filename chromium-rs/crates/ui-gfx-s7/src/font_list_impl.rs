// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The implementation of a font list, `gfx::FontListImpl`
//! (`ui/gfx/font_list_impl.h` and `.cc`).
//!
//! A font list is a list of fonts, or a description string, or both. Each
//! form is made from the other when it is first asked for.
//!
//! The C++ parses description strings with `FontList::ParseDescription`.
//! That function is the `FontList` trait of `ui-gfx-s2`, whose implementation
//! is the caller's, so it is the type parameter `P` here. Fonts are made
//! through a `PlatformFontFactory` that the caller passes in.

use std::cell::{Cell, Ref, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

use ui_gfx_s2::font::{font_style, Font, PlatformFontFactory, Weight};
use ui_gfx_s2::font_list::FontList;

/// A list of fonts with a shared size and style, and the metrics they have
/// in common. Values of -1 (or `Weight::Invalid`) mean not yet cached.
pub struct FontListImpl<P: FontList> {
    factory: Rc<dyn PlatformFontFactory>,
    // Empty until the fonts are asked for, when the description is given.
    fonts: RefCell<Vec<Font>>,
    // Empty when the list was made from fonts.
    font_description_string: String,
    common_height: Cell<i32>,
    common_baseline: Cell<i32>,
    font_style: Cell<i32>,
    font_size: Cell<i32>,
    font_weight: Cell<Weight>,
    parser: PhantomData<P>,
}

/// Returns the description for `families`, `style`, `size_pixels` and
/// `weight`, such as `Arial,Italic Bold 12px`.
pub fn build_description(
    families: &[String],
    style: i32,
    size_pixels: i32,
    weight: Weight,
) -> String {
    let mut description = families.join(",");
    description.push(',');
    if style & font_style::ITALIC != 0 {
        description.push_str("Italic ");
    }
    let weight_name = match weight {
        Weight::Thin => "Thin ",
        Weight::ExtraLight => "Ultra-Light ",
        Weight::Light => "Light ",
        Weight::Medium => "Medium ",
        Weight::SemiBold => "Semi-Bold ",
        Weight::Bold => "Bold ",
        Weight::ExtraBold => "Ultra-Bold ",
        Weight::Black => "Heavy ",
        Weight::Normal | Weight::Invalid => "",
    };
    description.push_str(weight_name);
    description.push_str(&size_pixels.to_string());
    description.push_str("px");
    description
}

impl<P: FontList> FontListImpl<P> {
    fn with_parts(
        factory: Rc<dyn PlatformFontFactory>,
        fonts: Vec<Font>,
        font_description_string: String,
        font_style: i32,
        font_size: i32,
        font_weight: Weight,
    ) -> Self {
        Self {
            factory,
            fonts: RefCell::new(fonts),
            font_description_string,
            common_height: Cell::new(-1),
            common_baseline: Cell::new(-1),
            font_style: Cell::new(font_style),
            font_size: Cell::new(font_size),
            font_weight: Cell::new(font_weight),
            parser: PhantomData,
        }
    }

    /// Makes a font list from a description string, such as
    /// `Arial,Italic Bold 12px`. The description ends with `px`.
    pub fn from_description(
        factory: Rc<dyn PlatformFontFactory>,
        font_description_string: &str,
    ) -> Self {
        debug_assert!(!font_description_string.is_empty());
        debug_assert!(font_description_string.ends_with("px"));
        Self::with_parts(
            factory,
            Vec::new(),
            font_description_string.to_string(),
            -1,
            -1,
            Weight::Invalid,
        )
    }

    /// Makes a font list from font names, a style, a size in pixels and a
    /// weight.
    pub fn from_names(
        factory: Rc<dyn PlatformFontFactory>,
        font_names: &[String],
        font_style: i32,
        font_size: i32,
        font_weight: Weight,
    ) -> Self {
        debug_assert!(!font_names.is_empty());
        debug_assert!(font_names.first().is_some_and(|name| !name.is_empty()));
        let description = build_description(font_names, font_style, font_size, font_weight);
        Self::with_parts(
            factory,
            Vec::new(),
            description,
            font_style,
            font_size,
            font_weight,
        )
    }

    /// Makes a font list from fonts. All fonts should have the same style and
    /// size. The style, size and weight are those of the first font.
    pub fn from_fonts(factory: Rc<dyn PlatformFontFactory>, fonts: Vec<Font>) -> Self {
        debug_assert!(!fonts.is_empty());
        let (font_style, font_size, font_weight) = match fonts.first() {
            Some(first) => (first.get_style(), first.get_font_size(), first.get_weight()),
            None => (-1, -1, Weight::Invalid),
        };
        for font in fonts.iter().skip(1) {
            debug_assert_eq!(font.get_style(), font_style);
            debug_assert_eq!(font.get_font_size(), font_size);
        }
        Self::with_parts(
            factory,
            fonts,
            String::new(),
            font_style,
            font_size,
            font_weight,
        )
    }

    /// Makes a font list from one font.
    pub fn from_font(factory: Rc<dyn PlatformFontFactory>, font: Font) -> Self {
        Self::with_parts(factory, vec![font], String::new(), -1, -1, Weight::Invalid)
    }

    /// Returns a font list with the same font names, resized by `size_delta`
    /// pixels and with the given style and weight. The size is at least 1.
    /// The size sum saturates at the bounds of `i32`.
    pub fn derive(&self, size_delta: i32, font_style: i32, weight: Weight) -> Self {
        // If there is a font vector, derive from that.
        let derived: Option<Vec<Font>> = {
            let fonts = self.fonts.borrow();
            if fonts.is_empty() {
                None
            } else {
                Some(
                    fonts
                        .iter()
                        .map(|font| font.derive(size_delta, font_style, weight))
                        .collect(),
                )
            }
        };
        if let Some(fonts) = derived {
            return Self::from_fonts(Rc::clone(&self.factory), fonts);
        }

        // Otherwise, parse the description and derive from it.
        let mut font_names = Vec::new();
        let mut old_style = 0;
        let mut old_size = 0;
        let mut old_weight = Weight::Invalid;
        assert!(
            P::parse_description(
                &self.font_description_string,
                &mut font_names,
                &mut old_style,
                &mut old_size,
                &mut old_weight,
            ),
            "font description does not parse"
        );
        let size = old_size.saturating_add(size_delta).max(1);
        Self::from_names(
            Rc::clone(&self.factory),
            &font_names,
            font_style,
            size,
            weight,
        )
    }

    /// Returns the height of the list: the largest ascent plus the largest
    /// descent of its fonts.
    pub fn get_height(&self) -> i32 {
        if self.common_height.get() == -1 {
            self.cache_common_font_height_and_baseline();
        }
        self.common_height.get()
    }

    /// Returns the baseline of the list: the largest baseline of its fonts.
    pub fn get_baseline(&self) -> i32 {
        if self.common_baseline.get() == -1 {
            self.cache_common_font_height_and_baseline();
        }
        self.common_baseline.get()
    }

    /// Returns the cap height of the primary font.
    pub fn get_cap_height(&self) -> i32 {
        // Assume the primary font is used to render Latin characters.
        self.get_primary_font().get_cap_height()
    }

    /// Returns the expected width in pixels of `length` characters, from the
    /// primary font.
    pub fn get_expected_text_width(&self, length: i32) -> i32 {
        self.get_primary_font().get_expected_text_width(length)
    }

    /// Returns the style flags (the bits of `font_style`).
    pub fn get_font_style(&self) -> i32 {
        if self.font_style.get() == -1 {
            self.cache_font_style_and_size();
        }
        self.font_style.get()
    }

    /// Returns the font size in pixels.
    pub fn get_font_size(&self) -> i32 {
        if self.font_size.get() == -1 {
            self.cache_font_style_and_size();
        }
        self.font_size.get()
    }

    /// Returns the font weight.
    pub fn get_font_weight(&self) -> Weight {
        if self.font_weight.get() == Weight::Invalid {
            self.cache_font_style_and_size();
        }
        self.font_weight.get()
    }

    /// Returns the fonts, made from the description on first use.
    pub fn get_fonts(&self) -> Ref<'_, Vec<Font>> {
        if self.fonts.borrow().is_empty() {
            self.make_fonts_from_description();
        }
        self.fonts.borrow()
    }

    /// Returns the first font of the list.
    ///
    /// # Panics
    ///
    /// Panics if the list has no fonts.
    pub fn get_primary_font(&self) -> Ref<'_, Font> {
        Ref::map(self.get_fonts(), |fonts| &fonts[0])
    }

    fn make_fonts_from_description(&self) {
        debug_assert!(!self.font_description_string.is_empty());
        let mut font_names = Vec::new();
        // The underline bit may already be in `font_style`, and the
        // description may not have it, so a valid `font_style` is kept.
        let mut style = 0;
        let mut size = 0;
        let mut weight = Weight::Invalid;
        assert!(
            P::parse_description(
                &self.font_description_string,
                &mut font_names,
                &mut style,
                &mut size,
                &mut weight,
            ),
            "font description does not parse"
        );
        self.font_size.set(size);
        self.font_weight.set(weight);
        if self.font_style.get() == -1 {
            self.font_style.set(style);
        }
        let font_style = self.font_style.get();

        let mut fonts = self.fonts.borrow_mut();
        for font_name in &font_names {
            debug_assert!(!font_name.is_empty());
            let font = Font::from_name_and_size(self.factory.as_ref(), font_name, size);
            if font_style == font_style::NORMAL && weight == Weight::Normal {
                fonts.push(font);
            } else {
                fonts.push(font.derive(0, font_style, weight));
            }
        }
    }

    fn cache_common_font_height_and_baseline(&self) {
        let mut ascent = 0;
        let mut descent = 0;
        {
            let fonts = self.get_fonts();
            for font in fonts.iter() {
                ascent = ascent.max(font.get_baseline());
                descent = descent.max(font.get_height().saturating_sub(font.get_baseline()));
            }
        }
        self.common_height.set(ascent.saturating_add(descent));
        self.common_baseline.set(ascent);
    }

    fn cache_font_style_and_size(&self) {
        let from_first_font = self
            .fonts
            .borrow()
            .first()
            .map(|font| (font.get_style(), font.get_font_size(), font.get_weight()));
        match from_first_font {
            Some((style, size, weight)) => {
                self.font_style.set(style);
                self.font_size.set(size);
                self.font_weight.set(weight);
            }
            None => {
                let mut font_names = Vec::new();
                let mut style = 0;
                let mut size = 0;
                let mut weight = Weight::Invalid;
                assert!(
                    P::parse_description(
                        &self.font_description_string,
                        &mut font_names,
                        &mut style,
                        &mut size,
                        &mut weight,
                    ),
                    "font description does not parse"
                );
                self.font_style.set(style);
                self.font_size.set(size);
                self.font_weight.set(weight);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_has_families_style_weight_and_size() {
        let families = vec!["Arial".to_string(), "Helvetica".to_string()];
        assert_eq!(
            build_description(&families, 0, 12, Weight::Normal),
            "Arial,Helvetica,12px"
        );
        assert_eq!(
            build_description(&families, font_style::ITALIC, 12, Weight::Bold),
            "Arial,Helvetica,Italic Bold 12px"
        );
    }

    #[test]
    fn description_names_every_weight() {
        let names = [
            (Weight::Thin, "Thin "),
            (Weight::ExtraLight, "Ultra-Light "),
            (Weight::Light, "Light "),
            (Weight::Medium, "Medium "),
            (Weight::SemiBold, "Semi-Bold "),
            (Weight::Bold, "Bold "),
            (Weight::ExtraBold, "Ultra-Bold "),
            (Weight::Black, "Heavy "),
            (Weight::Normal, ""),
            (Weight::Invalid, ""),
        ];
        let families = vec!["Font".to_string()];
        for (weight, name) in names {
            assert_eq!(
                build_description(&families, 0, 9, weight),
                format!("Font,{name}9px")
            );
        }
    }
}
