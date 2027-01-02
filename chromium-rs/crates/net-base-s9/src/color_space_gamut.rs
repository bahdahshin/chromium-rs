// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/graphics/color_space_gamut.h`
//! and `color_space_gamut.cc`: the gamut of the screen, from its color space.
//!
//! The C++ code calls `DisplayColorSpaces::GetScreenInfoColorSpace` and Skia's
//! `FractionGamutCovered`. Neither is in the tree, so they are the trait
//! [`ColorSpaceGamutServices`], which the caller implements.

use dbus_s1::skcolorspace_primaries::named;
use ui_base_s1::screen_info::ScreenInfo;
use ui_gfx_s3::color_space::ColorSpace;

/// `blink::ColorSpaceGamut`: how much of the standard gamuts the screen covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpaceGamut {
    SRGB = 3,
    P3 = 5,
    BT2020 = 8,
}

/// The calls of `color_space_gamut.cc` that need Skia or the display code.
pub trait ColorSpaceGamutServices {
    /// `screen_info.display_color_spaces.GetScreenInfoColorSpace()`.
    fn screen_info_color_space(&self, screen_info: &ScreenInfo) -> ColorSpace;

    /// `skia::FractionGamutCovered(sk_color_space, primaries)` for the Skia
    /// color space of `color_space`, from 0 to 1. `None` if `color_space` has no
    /// Skia color space (`ToSkColorSpace` gives null), then the C++ does not
    /// compare gamuts.
    fn fraction_gamut_covered(
        &self,
        color_space: &ColorSpace,
        primaries: &dbus_s1::skcolorspace_primaries::ColorSpacePrimaries,
    ) -> Option<f32>;
}

/// `color_space_utilities::GetColorSpaceGamut`: the gamut of the screen.
pub fn get_color_space_gamut(
    services: &impl ColorSpaceGamutServices,
    screen_info: &ScreenInfo,
) -> ColorSpaceGamut {
    let color_space = services.screen_info_color_space(screen_info);
    if !color_space.is_valid() {
        return ColorSpaceGamut::SRGB;
    }
    if color_space.is_hdr() {
        return ColorSpaceGamut::P3;
    }
    if let Some(fraction) = services.fraction_gamut_covered(&color_space, &named::REC2020) {
        if fraction >= 0.9 {
            return ColorSpaceGamut::BT2020;
        }
        let p3 = services
            .fraction_gamut_covered(&color_space, &named::P3)
            .unwrap_or(0.0);
        if p3 >= 0.9 {
            return ColorSpaceGamut::P3;
        }
    }
    ColorSpaceGamut::SRGB
}
