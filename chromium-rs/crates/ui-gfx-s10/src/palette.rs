// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/color/dynamic_color/palette.h` and `.cc`: the tonal palettes of a
//! dynamic color scheme.
//!
//! A tonal palette is a hue and a chroma, and `get` gives the color of one tone
//! of it. The conversions between colors and hue, chroma and tone are the
//! `material_color_utilities` library, whose sources are not in the tree. They
//! are the [`MaterialColorUtilities`] trait, which the caller supplies.
//!
//! The C++ `Palette` class is pure virtual, so it is a trait.

/// `SkColor`: an ARGB color, as in `third-party-api`'s callers.
pub type SkColor = u32;

/// `material_color_utilities::Cam`: the hue and chroma of a color, which is
/// all that a tonal palette keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cam {
    /// The hue.
    pub hue: f64,
    /// The chroma.
    pub chroma: f64,
}

/// The functions of `material_color_utilities` that this file calls.
pub trait MaterialColorUtilities {
    /// `CamFromInt(argb)`: the hue and chroma of the color.
    fn cam_from_int(&self, argb: u32) -> Cam;

    /// `IntFromHcl(hue, chroma, tone)`: the ARGB color with those values.
    fn int_from_hcl(&self, hue: f64, chroma: f64, tone: f64) -> u32;
}

/// `ui::TonalPalette`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TonalPalette {
    hue: f64,
    chroma: f64,
}

impl TonalPalette {
    /// `TonalPalette(seed_color)`: the hue and chroma of the seed color.
    pub fn from_seed_color(utilities: &impl MaterialColorUtilities, seed_color: SkColor) -> Self {
        let cam = utilities.cam_from_int(seed_color);
        Self {
            hue: cam.hue,
            chroma: cam.chroma,
        }
    }

    /// `TonalPalette(hue, chroma)`.
    pub fn new(hue: f64, chroma: f64) -> Self {
        Self { hue, chroma }
    }

    /// `get(tone)`: the color of `tone`, which is between 0 and 100.
    ///
    /// # Panics
    ///
    /// Panics if `tone` is not between 0 and 100, as the C++ `CHECK_LE` and
    /// `CHECK_GE` do.
    pub fn get(&self, utilities: &impl MaterialColorUtilities, tone: f32) -> SkColor {
        assert!(tone <= 100.0, "TonalPalette::get: tone is above 100");
        assert!(tone >= 0.0, "TonalPalette::get: tone is below 0");
        utilities.int_from_hcl(self.hue, self.chroma, f64::from(tone))
    }

    /// The hue of the palette.
    pub fn hue(&self) -> f64 {
        self.hue
    }

    /// The chroma of the palette.
    pub fn chroma(&self) -> f64 {
        self.chroma
    }
}

/// `ui::Palette`: the reference palette of a color configuration.
pub trait Palette {
    /// The primary palette.
    fn primary(&self) -> &TonalPalette;
    /// The secondary palette.
    fn secondary(&self) -> &TonalPalette;
    /// The tertiary palette.
    fn tertiary(&self) -> &TonalPalette;
    /// The neutral palette.
    fn neutral(&self) -> &TonalPalette;
    /// The neutral variant palette.
    fn neutral_variant(&self) -> &TonalPalette;
    /// The error palette.
    fn error(&self) -> &TonalPalette;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Gives the hue and chroma from the ARGB value, and records each call of
    /// `int_from_hcl`, so that the tests can see the arguments.
    #[derive(Default)]
    struct FakeUtilities {
        hcl_calls: RefCell<Vec<(f64, f64, f64)>>,
    }

    impl MaterialColorUtilities for FakeUtilities {
        fn cam_from_int(&self, argb: u32) -> Cam {
            Cam {
                hue: f64::from(argb),
                chroma: f64::from(argb) / 2.0,
            }
        }

        fn int_from_hcl(&self, hue: f64, chroma: f64, tone: f64) -> u32 {
            self.hcl_calls.borrow_mut().push((hue, chroma, tone));
            // A value that depends on all three inputs.
            (hue as u32)
                .wrapping_add(chroma as u32)
                .wrapping_add(tone as u32)
        }
    }

    #[test]
    fn seed_color_sets_hue_and_chroma_from_cam() {
        let utilities = FakeUtilities::default();
        let palette = TonalPalette::from_seed_color(&utilities, 0xff00_ff00);
        assert_eq!(palette.hue(), f64::from(0xff00_ff00u32));
        assert_eq!(palette.chroma(), f64::from(0xff00_ff00u32) / 2.0);
    }

    #[test]
    fn new_keeps_hue_and_chroma() {
        let palette = TonalPalette::new(12.5, 3.25);
        assert_eq!(palette.hue(), 12.5);
        assert_eq!(palette.chroma(), 3.25);
    }

    #[test]
    fn get_passes_hue_chroma_and_tone_to_the_library() {
        let utilities = FakeUtilities::default();
        let palette = TonalPalette::new(10.0, 4.0);
        assert_eq!(palette.get(&utilities, 50.5), 10 + 4 + 50);
        assert_eq!(*utilities.hcl_calls.borrow(), vec![(10.0, 4.0, 50.5)]);
    }

    #[test]
    fn get_accepts_both_ends_of_the_tone_range() {
        let utilities = FakeUtilities::default();
        let palette = TonalPalette::new(0.0, 0.0);
        assert_eq!(palette.get(&utilities, 0.0), 0);
        assert_eq!(palette.get(&utilities, 100.0), 100);
    }

    #[test]
    #[should_panic(expected = "above 100")]
    fn get_panics_above_100() {
        let utilities = FakeUtilities::default();
        let _ = TonalPalette::new(0.0, 0.0).get(&utilities, 100.5);
    }

    #[test]
    #[should_panic(expected = "below 0")]
    fn get_panics_below_0() {
        let utilities = FakeUtilities::default();
        let _ = TonalPalette::new(0.0, 0.0).get(&utilities, -0.5);
    }

    struct FakePalette {
        tonal: TonalPalette,
    }

    impl Palette for FakePalette {
        fn primary(&self) -> &TonalPalette {
            &self.tonal
        }
        fn secondary(&self) -> &TonalPalette {
            &self.tonal
        }
        fn tertiary(&self) -> &TonalPalette {
            &self.tonal
        }
        fn neutral(&self) -> &TonalPalette {
            &self.tonal
        }
        fn neutral_variant(&self) -> &TonalPalette {
            &self.tonal
        }
        fn error(&self) -> &TonalPalette {
            &self.tonal
        }
    }

    #[test]
    fn palette_trait_gives_each_palette() {
        let palette = FakePalette {
            tonal: TonalPalette::new(1.0, 2.0),
        };
        assert_eq!(palette.error(), &TonalPalette::new(1.0, 2.0));
        assert_eq!(palette.primary(), palette.neutral_variant());
    }
}
