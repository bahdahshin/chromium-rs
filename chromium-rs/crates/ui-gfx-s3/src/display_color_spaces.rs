// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/display_color_spaces.h`.
//!
//! The header has no `.cc` in this slice, so only its types and inline members
//! are here. The constructors and the other out-of-line methods are defined in
//! `display_color_spaces.cc`, which is not ported. See the crate documentation.

use components_viz_s1::shared_image_format::SharedImageFormat;
use dbus_s1::skcolorspace_primaries::ColorSpacePrimaries;

use crate::color_space::ColorSpace;

/// `gfx::ContentColorUsage`. The values are histogrammed, so their order must
/// not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentColorUsage {
    #[default]
    Srgb = 0,
    WideColorGamut = 1,
    Hdr = 2,
}

impl ContentColorUsage {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Hdr;
}

/// `gfx::ContentColorVolume`: how wide and how bright the content is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContentColorVolume {
    pub is_wide_color_gamut: bool,
    /// The headroom above SDR white. Zero for SDR content.
    pub hdr_headroom: f32,
}

impl ContentColorVolume {
    pub fn get_content_color_usage(&self) -> ContentColorUsage {
        if self.hdr_headroom > 0.0 {
            return ContentColorUsage::Hdr;
        }
        if self.is_wide_color_gamut {
            return ContentColorUsage::WideColorGamut;
        }
        ContentColorUsage::Srgb
    }

    /// Takes the wider gamut and the larger headroom of the two. The headroom
    /// is chosen as `std::max` chooses it, so a NaN is not ignored.
    pub fn union_with(&mut self, other: &Self) {
        self.is_wide_color_gamut |= other.is_wide_color_gamut;
        self.hdr_headroom = if self.hdr_headroom < other.hdr_headroom {
            other.hdr_headroom
        } else {
            self.hdr_headroom
        };
    }
}

/// `gfx::DisplayColorSpaces`: the color space and format that each kind of
/// content is shown in on a display.
///
/// The constructors are in `display_color_spaces.cc`, which is not ported, so
/// this struct cannot be built in this crate yet. Its fields are the C++
/// members, and the defaults of the C++ members are noted on each one.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayColorSpaces {
    /// The number of configurations is [`Self::CONFIG_COUNT`].
    color_spaces: [ColorSpace; DisplayColorSpaces::CONFIG_COUNT],
    formats: [SharedImageFormat; DisplayColorSpaces::CONFIG_COUNT],
    /// The default is `SkNamedPrimariesExt::kSRGB`.
    primaries: ColorSpacePrimaries,
    /// The default is `ColorSpace::kDefaultSDRWhiteLevel`.
    sdr_max_luminance_nits: f32,
    /// The default is 1: an HDR display with no headroom.
    hdr_max_luminance_relative: f32,
    /// The default is false.
    srgb_is_gamma22: bool,
}

impl DisplayColorSpaces {
    /// The number of color usage and alpha configurations.
    pub const CONFIG_COUNT: usize = 6;

    /// The maximum SDR luminance, in nits. It is not the default only on
    /// Windows.
    pub fn set_sdr_max_luminance_nits(&mut self, sdr_max_luminance_nits: f32) {
        self.sdr_max_luminance_nits = sdr_max_luminance_nits;
    }

    pub fn get_sdr_max_luminance_nits(&self) -> f32 {
        self.sdr_max_luminance_nits
    }

    /// The maximum luminance of HDR content, as a multiple of the SDR white
    /// luminance. A display with no HDR has 1.0.
    pub fn set_hdr_max_luminance_relative(&mut self, hdr_max_luminance_relative: f32) {
        self.hdr_max_luminance_relative = hdr_max_luminance_relative;
    }

    pub fn get_hdr_max_luminance_relative(&self) -> f32 {
        self.hdr_max_luminance_relative
    }

    /// Whether the display decodes the sRGB transfer function with a gamma 2.2
    /// curve. When it does, SDR content is decoded that way when it goes to an
    /// HDR output color space.
    pub fn set_srgb_is_gamma22(&mut self, srgb_is_gamma22: bool) {
        self.srgb_is_gamma22 = srgb_is_gamma22;
    }

    pub fn srgb_is_gamma22(&self) -> bool {
        self.srgb_is_gamma22
    }

    /// The primaries that define the gamut of the display.
    pub fn get_primaries(&self) -> &ColorSpacePrimaries {
        &self.primaries
    }

    pub fn set_primaries(&mut self, primaries: ColorSpacePrimaries) {
        self.primaries = primaries;
    }
}

/// `gfx::DisplayColorSpacesRef`: a shared, read-only `DisplayColorSpaces`.
/// Its constructors are not ported. See [`DisplayColorSpaces`].
#[derive(Debug)]
pub struct DisplayColorSpacesRef {
    color_spaces: DisplayColorSpaces,
}

impl DisplayColorSpacesRef {
    pub fn color_spaces(&self) -> &DisplayColorSpaces {
        &self.color_spaces
    }
}
