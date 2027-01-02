// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/public/mojom/blend_mode_mojom_traits.h`.
//!
//! The C++ maps each blend mode of Skia to the mojom enum, and back. The
//! mojom enum is [`chromium_mojom::skia::public::mojom::blend_mode::BlendMode`].
//! The Skia enum `SkBlendMode` is not in the source tree. [`SkBlendMode`] here
//! has the 29 modes that this header maps, with the names of the C++ without
//! the `k` prefix.

use chromium_mojom::skia::public::mojom::blend_mode::BlendMode;

/// The blend modes of `SkBlendMode` that the mojom maps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkBlendMode {
    Clear,
    Src,
    Dst,
    SrcOver,
    DstOver,
    SrcIn,
    DstIn,
    SrcOut,
    DstOut,
    SrcATop,
    DstATop,
    Xor,
    Plus,
    Modulate,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Multiply,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

/// Converts a Skia blend mode to the mojom enum. `EnumTraits::ToMojom`.
pub fn to_mojom(input: SkBlendMode) -> BlendMode {
    match input {
        SkBlendMode::Clear => BlendMode::kClear,
        SkBlendMode::Src => BlendMode::kSrc,
        SkBlendMode::Dst => BlendMode::kDst,
        SkBlendMode::SrcOver => BlendMode::kSrcOver,
        SkBlendMode::DstOver => BlendMode::kDstOver,
        SkBlendMode::SrcIn => BlendMode::kSrcIn,
        SkBlendMode::DstIn => BlendMode::kDstIn,
        SkBlendMode::SrcOut => BlendMode::kSrcOut,
        SkBlendMode::DstOut => BlendMode::kDstOut,
        SkBlendMode::SrcATop => BlendMode::kSrcATop,
        SkBlendMode::DstATop => BlendMode::kDstATop,
        SkBlendMode::Xor => BlendMode::kXor,
        SkBlendMode::Plus => BlendMode::kPlus,
        SkBlendMode::Modulate => BlendMode::kModulate,
        SkBlendMode::Screen => BlendMode::kScreen,
        SkBlendMode::Overlay => BlendMode::kOverlay,
        SkBlendMode::Darken => BlendMode::kDarken,
        SkBlendMode::Lighten => BlendMode::kLighten,
        SkBlendMode::ColorDodge => BlendMode::kColorDodge,
        SkBlendMode::ColorBurn => BlendMode::kColorBurn,
        SkBlendMode::HardLight => BlendMode::kHardLight,
        SkBlendMode::SoftLight => BlendMode::kSoftLight,
        SkBlendMode::Difference => BlendMode::kDifference,
        SkBlendMode::Exclusion => BlendMode::kExclusion,
        SkBlendMode::Multiply => BlendMode::kMultiply,
        SkBlendMode::Hue => BlendMode::kHue,
        SkBlendMode::Saturation => BlendMode::kSaturation,
        SkBlendMode::Color => BlendMode::kColor,
        SkBlendMode::Luminosity => BlendMode::kLuminosity,
    }
}

/// Converts a mojom blend mode to Skia. `EnumTraits::FromMojom`.
pub fn from_mojom(input: BlendMode) -> SkBlendMode {
    match input {
        BlendMode::kClear => SkBlendMode::Clear,
        BlendMode::kSrc => SkBlendMode::Src,
        BlendMode::kDst => SkBlendMode::Dst,
        BlendMode::kSrcOver => SkBlendMode::SrcOver,
        BlendMode::kDstOver => SkBlendMode::DstOver,
        BlendMode::kSrcIn => SkBlendMode::SrcIn,
        BlendMode::kDstIn => SkBlendMode::DstIn,
        BlendMode::kSrcOut => SkBlendMode::SrcOut,
        BlendMode::kDstOut => SkBlendMode::DstOut,
        BlendMode::kSrcATop => SkBlendMode::SrcATop,
        BlendMode::kDstATop => SkBlendMode::DstATop,
        BlendMode::kXor => SkBlendMode::Xor,
        BlendMode::kPlus => SkBlendMode::Plus,
        BlendMode::kModulate => SkBlendMode::Modulate,
        BlendMode::kScreen => SkBlendMode::Screen,
        BlendMode::kOverlay => SkBlendMode::Overlay,
        BlendMode::kDarken => SkBlendMode::Darken,
        BlendMode::kLighten => SkBlendMode::Lighten,
        BlendMode::kColorDodge => SkBlendMode::ColorDodge,
        BlendMode::kColorBurn => SkBlendMode::ColorBurn,
        BlendMode::kHardLight => SkBlendMode::HardLight,
        BlendMode::kSoftLight => SkBlendMode::SoftLight,
        BlendMode::kDifference => SkBlendMode::Difference,
        BlendMode::kExclusion => SkBlendMode::Exclusion,
        BlendMode::kMultiply => SkBlendMode::Multiply,
        BlendMode::kHue => SkBlendMode::Hue,
        BlendMode::kSaturation => SkBlendMode::Saturation,
        BlendMode::kColor => SkBlendMode::Color,
        BlendMode::kLuminosity => SkBlendMode::Luminosity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [SkBlendMode; 29] = [
        SkBlendMode::Clear,
        SkBlendMode::Src,
        SkBlendMode::Dst,
        SkBlendMode::SrcOver,
        SkBlendMode::DstOver,
        SkBlendMode::SrcIn,
        SkBlendMode::DstIn,
        SkBlendMode::SrcOut,
        SkBlendMode::DstOut,
        SkBlendMode::SrcATop,
        SkBlendMode::DstATop,
        SkBlendMode::Xor,
        SkBlendMode::Plus,
        SkBlendMode::Modulate,
        SkBlendMode::Screen,
        SkBlendMode::Overlay,
        SkBlendMode::Darken,
        SkBlendMode::Lighten,
        SkBlendMode::ColorDodge,
        SkBlendMode::ColorBurn,
        SkBlendMode::HardLight,
        SkBlendMode::SoftLight,
        SkBlendMode::Difference,
        SkBlendMode::Exclusion,
        SkBlendMode::Multiply,
        SkBlendMode::Hue,
        SkBlendMode::Saturation,
        SkBlendMode::Color,
        SkBlendMode::Luminosity,
    ];

    #[test]
    fn every_mode_round_trips() {
        for mode in ALL {
            assert_eq!(from_mojom(to_mojom(mode)), mode);
        }
    }

    #[test]
    fn modes_map_to_the_mojom_names() {
        assert_eq!(to_mojom(SkBlendMode::Clear), BlendMode::kClear);
        assert_eq!(to_mojom(SkBlendMode::SrcOver), BlendMode::kSrcOver);
        assert_eq!(to_mojom(SkBlendMode::Luminosity), BlendMode::kLuminosity);
        assert_eq!(from_mojom(BlendMode::kHardLight), SkBlendMode::HardLight);
        assert_eq!(from_mojom(BlendMode::kPlus), SkBlendMode::Plus);
    }
}
