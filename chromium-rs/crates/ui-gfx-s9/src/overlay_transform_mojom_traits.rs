// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/overlay_transform_mojom_traits.h`: the mojom enum conversions
//! of `gfx::OverlayTransform`. Both enums have the same nine values, so both
//! directions are total. The C++ `NOTREACHED` after each switch cannot be
//! reached, and Rust needs no such arm.

use chromium_mojom::ui::gfx::mojom::overlay_transform as mojom;
use ui_gfx_s4::overlay_transform::OverlayTransform;

/// `EnumTraits<OverlayTransform, gfx::OverlayTransform>::ToMojom`.
pub fn overlay_transform_to_mojom(format: OverlayTransform) -> mojom::OverlayTransform {
    match format {
        OverlayTransform::Invalid => mojom::OverlayTransform::OVERLAY_TRANSFORM_INVALID,
        OverlayTransform::None => mojom::OverlayTransform::OVERLAY_TRANSFORM_NONE,
        OverlayTransform::FlipHorizontal => {
            mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_HORIZONTAL
        }
        OverlayTransform::FlipVertical => mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL,
        OverlayTransform::RotateClockwise90 => {
            mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_90
        }
        OverlayTransform::RotateClockwise180 => {
            mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_180
        }
        OverlayTransform::RotateClockwise270 => {
            mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_270
        }
        OverlayTransform::FlipVerticalClockwise90 => {
            mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL_CLOCKWISE_90
        }
        OverlayTransform::FlipVerticalClockwise270 => {
            mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL_CLOCKWISE_270
        }
    }
}

/// `EnumTraits<OverlayTransform, gfx::OverlayTransform>::FromMojom`.
pub fn overlay_transform_from_mojom(input: mojom::OverlayTransform) -> OverlayTransform {
    match input {
        mojom::OverlayTransform::OVERLAY_TRANSFORM_INVALID => OverlayTransform::Invalid,
        mojom::OverlayTransform::OVERLAY_TRANSFORM_NONE => OverlayTransform::None,
        mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_HORIZONTAL => {
            OverlayTransform::FlipHorizontal
        }
        mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL => OverlayTransform::FlipVertical,
        mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_90 => {
            OverlayTransform::RotateClockwise90
        }
        mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_180 => {
            OverlayTransform::RotateClockwise180
        }
        mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_270 => {
            OverlayTransform::RotateClockwise270
        }
        mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL_CLOCKWISE_90 => {
            OverlayTransform::FlipVerticalClockwise90
        }
        mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL_CLOCKWISE_270 => {
            OverlayTransform::FlipVerticalClockwise270
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_round_trips_in_the_same_order() {
        let pairs = [
            (
                OverlayTransform::Invalid,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_INVALID,
            ),
            (
                OverlayTransform::None,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_NONE,
            ),
            (
                OverlayTransform::FlipHorizontal,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_HORIZONTAL,
            ),
            (
                OverlayTransform::FlipVertical,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL,
            ),
            (
                OverlayTransform::RotateClockwise90,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_90,
            ),
            (
                OverlayTransform::RotateClockwise180,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_180,
            ),
            (
                OverlayTransform::RotateClockwise270,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_ROTATE_CLOCKWISE_270,
            ),
            (
                OverlayTransform::FlipVerticalClockwise90,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL_CLOCKWISE_90,
            ),
            (
                OverlayTransform::FlipVerticalClockwise270,
                mojom::OverlayTransform::OVERLAY_TRANSFORM_FLIP_VERTICAL_CLOCKWISE_270,
            ),
        ];
        for (gfx, mojo) in pairs {
            assert_eq!(overlay_transform_to_mojom(gfx), mojo);
            assert_eq!(overlay_transform_from_mojom(mojo), gfx);
        }
    }
}
