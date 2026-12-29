// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/viz/public/cpp/compositing/vertical_scroll_direction_mojom_traits.h`.
//! The C++ header is an `EnumTraits` with a `NOTREACHED()` after each switch.
//! Both sides list every value, so the Rust maps are total.

use chromium_mojom::services::viz::public::mojom::compositing::vertical_scroll_direction::VerticalScrollDirection as Wire;
use components_viz_s1::vertical_scroll_direction::VerticalScrollDirection;

/// `EnumTraits<viz::mojom::VerticalScrollDirection, viz::VerticalScrollDirection>::ToMojom`.
pub fn to_mojom(direction: VerticalScrollDirection) -> Wire {
    match direction {
        VerticalScrollDirection::Null => Wire::kNull,
        VerticalScrollDirection::Down => Wire::kDown,
        VerticalScrollDirection::Up => Wire::kUp,
    }
}

/// `EnumTraits<viz::mojom::VerticalScrollDirection, viz::VerticalScrollDirection>::FromMojom`.
pub fn from_mojom(direction: Wire) -> VerticalScrollDirection {
    match direction {
        Wire::kNull => VerticalScrollDirection::Null,
        Wire::kDown => VerticalScrollDirection::Down,
        Wire::kUp => VerticalScrollDirection::Up,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_value() {
        for direction in [
            VerticalScrollDirection::Null,
            VerticalScrollDirection::Down,
            VerticalScrollDirection::Up,
        ] {
            assert_eq!(from_mojom(to_mojom(direction)), direction);
        }
    }

    #[test]
    fn maps_to_the_mojom_values() {
        assert_eq!(to_mojom(VerticalScrollDirection::Null), Wire::kNull);
        assert_eq!(to_mojom(VerticalScrollDirection::Down), Wire::kDown);
        assert_eq!(to_mojom(VerticalScrollDirection::Up), Wire::kUp);
    }
}
