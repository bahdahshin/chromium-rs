// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/font_render_params.h`: the `FontRenderParams` type, which says how
//! text is rendered on Linux. The query, `GetFontRenderParams` and the global
//! settings of that header are not ported here. Those are in
//! `font_render_params.cc`, which is not in this slice.
//!
//! The Skia gamma values, `SK_GAMMA_CONTRAST` and `SK_GAMMA_EXPONENT`, are the
//! ones that `skia/BUILD.gn` sets for Linux and ChromeOS.

/// `SK_GAMMA_CONTRAST`: the default text contrast, from `skia/BUILD.gn`.
pub const SK_GAMMA_CONTRAST: f32 = 0.2;

/// `SK_GAMMA_EXPONENT`: the default text gamma, from `skia/BUILD.gn`.
pub const SK_GAMMA_EXPONENT: f32 = 1.2;

/// `FontRenderParams::Hinting`: the level of hinting to apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hinting {
    /// `HINTING_NONE`.
    None = 0,
    /// `HINTING_SLIGHT`.
    Slight = 1,
    /// `HINTING_MEDIUM`.
    Medium = 2,
    /// `HINTING_FULL`.
    Full = 3,
}

/// `FontRenderParams::SubpixelRendering`: the subpixel order of the display,
/// or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubpixelRendering {
    /// `SUBPIXEL_RENDERING_NONE`.
    None = 0,
    /// `SUBPIXEL_RENDERING_RGB`.
    Rgb = 1,
    /// `SUBPIXEL_RENDERING_BGR`.
    Bgr = 2,
    /// `SUBPIXEL_RENDERING_VRGB`.
    Vrgb = 3,
    /// `SUBPIXEL_RENDERING_VBGR`.
    Vbgr = 4,
}

/// `gfx::FontRenderParams`: a collection of parameters that describe how text
/// should be rendered on Linux.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontRenderParams {
    /// Antialiasing. It is grayscale when `subpixel_rendering` is
    /// [`SubpixelRendering::None`], and RGBA otherwise.
    pub antialiasing: bool,
    /// Subpixel positioning, that is fractional X positions for glyphs.
    pub subpixel_positioning: bool,
    /// True to use FreeType's autohinter, not the font's own hinting
    /// instructions.
    pub autohinter: bool,
    /// True to use the embedded bitmaps of fonts.
    pub use_bitmaps: bool,
    /// The level of hinting.
    pub hinting: Hinting,
    /// Whether subpixel rendering is used, and the display's subpixel order.
    pub subpixel_rendering: SubpixelRendering,
    /// Text contrast, defaulted to Skia's fixed value.
    pub text_contrast: f32,
    /// Text gamma, defaulted to Skia's fixed value.
    pub text_gamma: f32,
}

impl Default for FontRenderParams {
    fn default() -> Self {
        FontRenderParams {
            antialiasing: true,
            subpixel_positioning: true,
            autohinter: false,
            use_bitmaps: false,
            hinting: Hinting::Medium,
            subpixel_rendering: SubpixelRendering::None,
            text_contrast: SK_GAMMA_CONTRAST,
            text_gamma: SK_GAMMA_EXPONENT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_header() {
        let params = FontRenderParams::default();
        assert!(params.antialiasing);
        assert!(params.subpixel_positioning);
        assert!(!params.autohinter);
        assert!(!params.use_bitmaps);
        assert_eq!(Hinting::Medium, params.hinting);
        assert_eq!(SubpixelRendering::None, params.subpixel_rendering);
        assert_eq!(SK_GAMMA_CONTRAST, params.text_contrast);
        assert_eq!(SK_GAMMA_EXPONENT, params.text_gamma);
    }

    #[test]
    fn enum_values_match_the_header() {
        assert_eq!(0, Hinting::None as i32);
        assert_eq!(3, Hinting::Full as i32);
        assert_eq!(0, SubpixelRendering::None as i32);
        assert_eq!(4, SubpixelRendering::Vbgr as i32);
    }
}
