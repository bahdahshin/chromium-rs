// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/viz/privileged/cpp/overlay_strategy_mojom_traits.h`: the enum
//! conversions of `viz::OverlayStrategy`.
//!
//! `UnderlayCast` is not ported: in `components-viz-s4` that variant exists
//! only behind the `cast-overlay-strategy` feature, which this crate does not
//! enable. `overlay_strategy_to_mojom` and `overlay_strategy_from_mojom` give
//! `None` for it, so a message with that value is rejected.

use chromium_mojom::services::viz::privileged::mojom::compositing::overlay_strategy as mojom;
use components_viz_s4::overlay_strategy::OverlayStrategy;

/// `EnumTraits<viz::mojom::OverlayStrategy, viz::OverlayStrategy>::ToMojom`
/// for the values the crate has. `None` for the values it does not have.
pub fn overlay_strategy_to_mojom(reason: OverlayStrategy) -> Option<mojom::OverlayStrategy> {
    match reason {
        OverlayStrategy::Fullscreen => Some(mojom::OverlayStrategy::kFullscreen),
        OverlayStrategy::SingleOnTop => Some(mojom::OverlayStrategy::kSingleOnTop),
        OverlayStrategy::Underlay => Some(mojom::OverlayStrategy::kUnderlay),
        _ => None,
    }
}

/// `EnumTraits<viz::mojom::OverlayStrategy, viz::OverlayStrategy>::FromMojom`
/// for the values the crate has.
pub fn overlay_strategy_from_mojom(reason: mojom::OverlayStrategy) -> Option<OverlayStrategy> {
    match reason {
        mojom::OverlayStrategy::kFullscreen => Some(OverlayStrategy::Fullscreen),
        mojom::OverlayStrategy::kSingleOnTop => Some(OverlayStrategy::SingleOnTop),
        mojom::OverlayStrategy::kUnderlay => Some(OverlayStrategy::Underlay),
        _ => None,
    }
}
