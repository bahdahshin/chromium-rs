// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/overlay_priority_hint_mojom_traits.h`: the enum conversions of `gfx::OverlayPriorityHint`.
//!
//! The generated `OverlayPriorityHint` enum is not in `chromium-mojom`. The
//! conversions are the default methods of [`OverlayPriorityHintMojom`], and the generated type
//! supplies its values as associated constants.

use std::fmt::Debug;

use ui_gfx_s4::overlay_priority_hint::OverlayPriorityHint;

/// The generated `gfx::mojom::OverlayPriorityHint`, with its values.
pub trait OverlayPriorityHintMojom {
    /// `gfx::mojom::OverlayPriorityHint`.
    type Mojom: Copy + Eq + Debug;
    /// `gfx::mojom::OverlayPriorityHint::kNone`.
    const NONE: Self::Mojom;
    /// `gfx::mojom::OverlayPriorityHint::kRegular`.
    const REGULAR: Self::Mojom;
    /// `gfx::mojom::OverlayPriorityHint::kLowLatencyCanvas`.
    const LOW_LATENCY_CANVAS: Self::Mojom;
    /// `gfx::mojom::OverlayPriorityHint::kHardwareProtection`.
    const HARDWARE_PROTECTION: Self::Mojom;
    /// `gfx::mojom::OverlayPriorityHint::kVideo`.
    const VIDEO: Self::Mojom;

    /// `EnumTraits<gfx::mojom::OverlayPriorityHint, gfx::OverlayPriorityHint>::ToMojom`.
    fn to_mojom(input: OverlayPriorityHint) -> Self::Mojom {
        match input {
            OverlayPriorityHint::None => Self::NONE,
            OverlayPriorityHint::Regular => Self::REGULAR,
            OverlayPriorityHint::LowLatencyCanvas => Self::LOW_LATENCY_CANVAS,
            OverlayPriorityHint::HardwareProtection => Self::HARDWARE_PROTECTION,
            OverlayPriorityHint::Video => Self::VIDEO,
        }
    }

    /// `EnumTraits<gfx::mojom::OverlayPriorityHint, gfx::OverlayPriorityHint>::FromMojom`. `None`
    /// for a value that is not one of the generated ones.
    fn from_mojom(input: Self::Mojom) -> Option<OverlayPriorityHint> {
        if input == Self::NONE {
            Some(OverlayPriorityHint::None)
        } else if input == Self::REGULAR {
            Some(OverlayPriorityHint::Regular)
        } else if input == Self::LOW_LATENCY_CANVAS {
            Some(OverlayPriorityHint::LowLatencyCanvas)
        } else if input == Self::HARDWARE_PROTECTION {
            Some(OverlayPriorityHint::HardwareProtection)
        } else if input == Self::VIDEO {
            Some(OverlayPriorityHint::Video)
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
    enum FakeMojomOverlayPriorityHint {
        None,
        Regular,
        LowLatencyCanvas,
        HardwareProtection,
        Video,
    }

    struct FakeOverlayPriorityHint;

    impl OverlayPriorityHintMojom for FakeOverlayPriorityHint {
        type Mojom = FakeMojomOverlayPriorityHint;
        const NONE: FakeMojomOverlayPriorityHint = FakeMojomOverlayPriorityHint::None;
        const REGULAR: FakeMojomOverlayPriorityHint = FakeMojomOverlayPriorityHint::Regular;
        const LOW_LATENCY_CANVAS: FakeMojomOverlayPriorityHint =
            FakeMojomOverlayPriorityHint::LowLatencyCanvas;
        const HARDWARE_PROTECTION: FakeMojomOverlayPriorityHint =
            FakeMojomOverlayPriorityHint::HardwareProtection;
        const VIDEO: FakeMojomOverlayPriorityHint = FakeMojomOverlayPriorityHint::Video;
    }

    #[test]
    fn to_mojom_maps_each_value() {
        assert_eq!(
            FakeOverlayPriorityHint::to_mojom(OverlayPriorityHint::None),
            FakeMojomOverlayPriorityHint::None
        );
        assert_eq!(
            FakeOverlayPriorityHint::to_mojom(OverlayPriorityHint::Regular),
            FakeMojomOverlayPriorityHint::Regular
        );
        assert_eq!(
            FakeOverlayPriorityHint::to_mojom(OverlayPriorityHint::LowLatencyCanvas),
            FakeMojomOverlayPriorityHint::LowLatencyCanvas
        );
        assert_eq!(
            FakeOverlayPriorityHint::to_mojom(OverlayPriorityHint::HardwareProtection),
            FakeMojomOverlayPriorityHint::HardwareProtection
        );
        assert_eq!(
            FakeOverlayPriorityHint::to_mojom(OverlayPriorityHint::Video),
            FakeMojomOverlayPriorityHint::Video
        );
    }

    #[test]
    fn round_trip_every_value() {
        for value in [
            OverlayPriorityHint::None,
            OverlayPriorityHint::Regular,
            OverlayPriorityHint::LowLatencyCanvas,
            OverlayPriorityHint::HardwareProtection,
            OverlayPriorityHint::Video,
        ] {
            assert_eq!(
                FakeOverlayPriorityHint::from_mojom(FakeOverlayPriorityHint::to_mojom(value)),
                Some(value)
            );
        }
    }
}
