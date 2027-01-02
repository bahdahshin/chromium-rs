// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/overlay_type_mojom_traits.h`: the enum conversions of `gfx::OverlayType`.
//!
//! The generated `OverlayType` enum is not in `chromium-mojom`. The
//! conversions are the default methods of [`OverlayTypeMojom`], and the generated type
//! supplies its values as associated constants.

use std::fmt::Debug;

use ui_gfx_s4::overlay_type::OverlayType;

/// The generated `gfx::mojom::OverlayType`, with its values.
pub trait OverlayTypeMojom {
    /// `gfx::mojom::OverlayType`.
    type Mojom: Copy + Eq + Debug;
    /// `gfx::mojom::OverlayType::kSimple`.
    const SIMPLE: Self::Mojom;
    /// `gfx::mojom::OverlayType::kUnderlay`.
    const UNDERLAY: Self::Mojom;
    /// `gfx::mojom::OverlayType::kSingleOnTop`.
    const SINGLE_ON_TOP: Self::Mojom;
    /// `gfx::mojom::OverlayType::kFullScreen`.
    const FULL_SCREEN: Self::Mojom;

    /// `EnumTraits<gfx::mojom::OverlayType, gfx::OverlayType>::ToMojom`.
    fn to_mojom(input: OverlayType) -> Self::Mojom {
        match input {
            OverlayType::Simple => Self::SIMPLE,
            OverlayType::Underlay => Self::UNDERLAY,
            OverlayType::SingleOnTop => Self::SINGLE_ON_TOP,
            OverlayType::FullScreen => Self::FULL_SCREEN,
        }
    }

    /// `EnumTraits<gfx::mojom::OverlayType, gfx::OverlayType>::FromMojom`. `None`
    /// for a value that is not one of the generated ones.
    fn from_mojom(input: Self::Mojom) -> Option<OverlayType> {
        if input == Self::SIMPLE {
            Some(OverlayType::Simple)
        } else if input == Self::UNDERLAY {
            Some(OverlayType::Underlay)
        } else if input == Self::SINGLE_ON_TOP {
            Some(OverlayType::SingleOnTop)
        } else if input == Self::FULL_SCREEN {
            Some(OverlayType::FullScreen)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the generated enum: distinct values.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FakeMojomOverlayType {
        Simple,
        Underlay,
        SingleOnTop,
        FullScreen,
    }

    struct FakeOverlayType;

    impl OverlayTypeMojom for FakeOverlayType {
        type Mojom = FakeMojomOverlayType;
        const SIMPLE: FakeMojomOverlayType = FakeMojomOverlayType::Simple;
        const UNDERLAY: FakeMojomOverlayType = FakeMojomOverlayType::Underlay;
        const SINGLE_ON_TOP: FakeMojomOverlayType = FakeMojomOverlayType::SingleOnTop;
        const FULL_SCREEN: FakeMojomOverlayType = FakeMojomOverlayType::FullScreen;
    }

    #[test]
    fn to_mojom_maps_each_value() {
        assert_eq!(
            FakeOverlayType::to_mojom(OverlayType::Simple),
            FakeMojomOverlayType::Simple
        );
        assert_eq!(
            FakeOverlayType::to_mojom(OverlayType::Underlay),
            FakeMojomOverlayType::Underlay
        );
        assert_eq!(
            FakeOverlayType::to_mojom(OverlayType::SingleOnTop),
            FakeMojomOverlayType::SingleOnTop
        );
        assert_eq!(
            FakeOverlayType::to_mojom(OverlayType::FullScreen),
            FakeMojomOverlayType::FullScreen
        );
    }

    #[test]
    fn round_trip_every_value() {
        for value in [
            OverlayType::Simple,
            OverlayType::Underlay,
            OverlayType::SingleOnTop,
            OverlayType::FullScreen,
        ] {
            assert_eq!(
                FakeOverlayType::from_mojom(FakeOverlayType::to_mojom(value)),
                Some(value)
            );
        }
    }
}
