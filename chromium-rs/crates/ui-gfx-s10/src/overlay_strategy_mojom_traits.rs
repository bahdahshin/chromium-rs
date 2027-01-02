// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/viz/privileged/cpp/overlay_strategy_mojom_traits.h`: the enum
//! conversions of `viz::OverlayStrategy`.
//!
//! `UnderlayCast` is converted only with the `cast-overlay-strategy` feature of
//! this crate, which turns on the feature of `components-viz-s4` and stands for
//! `BUILDFLAG(ENABLE_CAST_OVERLAY_STRATEGY)`. Without it, `UnderlayCast` gives
//! `None`, as the C++ has no case for it either.

use chromium_mojom::services::viz::privileged::mojom::compositing::overlay_strategy as mojom;
use components_viz_s4::overlay_strategy::OverlayStrategy;

/// `EnumTraits<viz::mojom::OverlayStrategy, viz::OverlayStrategy>::ToMojom`.
/// `None` for a value that the build has no case for.
pub fn overlay_strategy_to_mojom(reason: OverlayStrategy) -> Option<mojom::OverlayStrategy> {
    match reason {
        OverlayStrategy::Fullscreen => Some(mojom::OverlayStrategy::kFullscreen),
        OverlayStrategy::SingleOnTop => Some(mojom::OverlayStrategy::kSingleOnTop),
        OverlayStrategy::Underlay => Some(mojom::OverlayStrategy::kUnderlay),
        #[cfg(feature = "cast-overlay-strategy")]
        OverlayStrategy::UnderlayCast => Some(mojom::OverlayStrategy::kUnderlayCast),
        _ => None,
    }
}

/// `EnumTraits<viz::mojom::OverlayStrategy, viz::OverlayStrategy>::FromMojom`.
/// `None` for a value that the build has no case for.
pub fn overlay_strategy_from_mojom(reason: mojom::OverlayStrategy) -> Option<OverlayStrategy> {
    match reason {
        mojom::OverlayStrategy::kFullscreen => Some(OverlayStrategy::Fullscreen),
        mojom::OverlayStrategy::kSingleOnTop => Some(OverlayStrategy::SingleOnTop),
        mojom::OverlayStrategy::kUnderlay => Some(OverlayStrategy::Underlay),
        #[cfg(feature = "cast-overlay-strategy")]
        mojom::OverlayStrategy::kUnderlayCast => Some(OverlayStrategy::UnderlayCast),
        #[cfg(not(feature = "cast-overlay-strategy"))]
        mojom::OverlayStrategy::kUnderlayCast => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values_map_both_ways() {
        for (value, mojom_value) in [
            (
                OverlayStrategy::Fullscreen,
                mojom::OverlayStrategy::kFullscreen,
            ),
            (
                OverlayStrategy::SingleOnTop,
                mojom::OverlayStrategy::kSingleOnTop,
            ),
            (OverlayStrategy::Underlay, mojom::OverlayStrategy::kUnderlay),
        ] {
            assert_eq!(overlay_strategy_to_mojom(value), Some(mojom_value));
            assert_eq!(overlay_strategy_from_mojom(mojom_value), Some(value));
        }
    }

    #[test]
    fn values_without_a_case_give_none() {
        assert_eq!(
            overlay_strategy_to_mojom(OverlayStrategy::NoStrategyUsed),
            None
        );
        assert_eq!(overlay_strategy_to_mojom(OverlayStrategy::Unknown), None);
    }

    #[cfg(feature = "cast-overlay-strategy")]
    #[test]
    fn underlay_cast_maps_both_ways() {
        assert_eq!(
            overlay_strategy_to_mojom(OverlayStrategy::UnderlayCast),
            Some(mojom::OverlayStrategy::kUnderlayCast)
        );
        assert_eq!(
            overlay_strategy_from_mojom(mojom::OverlayStrategy::kUnderlayCast),
            Some(OverlayStrategy::UnderlayCast)
        );
    }

    #[cfg(not(feature = "cast-overlay-strategy"))]
    #[test]
    fn underlay_cast_gives_none_without_the_feature() {
        assert_eq!(
            overlay_strategy_from_mojom(mojom::OverlayStrategy::kUnderlayCast),
            None
        );
    }
}
