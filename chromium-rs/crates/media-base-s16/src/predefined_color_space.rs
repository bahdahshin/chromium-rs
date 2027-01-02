// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/graphics/predefined_color_space.h`
//! and `.cc`.
//!
//! The predefined color spaces of the canvas and image APIs, and their
//! conversion to `gfx::ColorSpace` and to Skia color spaces.

use third_party_api::skia::ColorSpace as SkColorSpace;
use ui_gfx_s3::color_space::{ColorSpace, ColorSpaceSkia, PrimaryID, TransferID};

/// `blink::PredefinedColorSpace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredefinedColorSpace {
    SRGB,
    Rec2020,
    P3,
    Rec2100HLG,
    Rec2100PQ,
    SRGBLinear,
    DisplayP3Linear,
    Rec2100Linear,
}

/// `blink::PredefinedColorSpaceToGfxColorSpace`.
pub fn predefined_color_space_to_gfx_color_space(color_space: PredefinedColorSpace) -> ColorSpace {
    match color_space {
        PredefinedColorSpace::SRGB => ColorSpace::create_srgb(),
        PredefinedColorSpace::Rec2020 => ColorSpace::new(PrimaryID::Bt2020, TransferID::Gamma24),
        PredefinedColorSpace::P3 => ColorSpace::create_display_p3_d65(),
        PredefinedColorSpace::Rec2100HLG => ColorSpace::new(PrimaryID::Bt2020, TransferID::Hlg),
        PredefinedColorSpace::Rec2100PQ => ColorSpace::new(PrimaryID::Bt2020, TransferID::Pq),
        PredefinedColorSpace::SRGBLinear => ColorSpace::create_srgb_linear(),
        PredefinedColorSpace::DisplayP3Linear => ColorSpace::new(PrimaryID::P3, TransferID::Linear),
        PredefinedColorSpace::Rec2100Linear => {
            ColorSpace::new(PrimaryID::Bt2020, TransferID::Linear)
        }
    }
}

/// `blink::PredefinedColorSpaceToSkColorSpace`. The C++ calls
/// `ToSkColorSpace()` without an SDR white level, so this does the same. The
/// result is `None` where Skia has no color space for the value.
pub fn predefined_color_space_to_sk_color_space(
    color_space: PredefinedColorSpace,
    skia: &impl ColorSpaceSkia,
) -> Option<SkColorSpace> {
    predefined_color_space_to_gfx_color_space(color_space).to_sk_color_space(skia, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_is_create_srgb() {
        assert_eq!(
            predefined_color_space_to_gfx_color_space(PredefinedColorSpace::SRGB),
            ColorSpace::create_srgb()
        );
    }

    #[test]
    fn rec2100_spaces_use_bt2020_primaries() {
        assert_eq!(
            predefined_color_space_to_gfx_color_space(PredefinedColorSpace::Rec2100HLG),
            ColorSpace::new(PrimaryID::Bt2020, TransferID::Hlg)
        );
        assert_eq!(
            predefined_color_space_to_gfx_color_space(PredefinedColorSpace::Rec2100PQ),
            ColorSpace::new(PrimaryID::Bt2020, TransferID::Pq)
        );
        assert_eq!(
            predefined_color_space_to_gfx_color_space(PredefinedColorSpace::Rec2100Linear),
            ColorSpace::new(PrimaryID::Bt2020, TransferID::Linear)
        );
    }

    #[test]
    fn display_p3_linear_uses_p3_primaries_and_linear_transfer() {
        assert_eq!(
            predefined_color_space_to_gfx_color_space(PredefinedColorSpace::DisplayP3Linear),
            ColorSpace::new(PrimaryID::P3, TransferID::Linear)
        );
    }
}
