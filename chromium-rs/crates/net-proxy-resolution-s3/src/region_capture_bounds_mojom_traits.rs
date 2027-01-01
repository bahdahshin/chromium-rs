// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/viz/public/cpp/compositing/region_capture_bounds_mojom_traits.h`.
//!
//! The C++ header is a set of `StructTraits` specialisations. Here each trait
//! becomes a conversion function between the mojom type and the Rust type.
//! Reading cannot fail: the token and rectangle reads of the C++ never return
//! false, so the conversions are total.

use chromium_base::token::Token;
use chromium_mojom::mojo::public::mojom::base::token::Token as MojomToken;
use chromium_mojom::services::viz::public::mojom::compositing::region_capture_bounds::{
    CropIdBoundsPair as MojomCropIdBoundsPair, RegionCaptureBounds as MojomRegionCaptureBounds,
};
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Rect as MojomRect;
use components_viz_s3::region_capture_bounds::RegionCaptureBounds;
use std::collections::BTreeMap;
use ui_gfx_s2::geometry::rect::Rect;

/// `mojo::CropIdBoundsPair`: one crop id with its bounds, as the mojom form
/// carries them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CropIdBoundsPair {
    pub crop_id: Token,
    pub bounds: Rect,
}

/// `StructTraits<CropIdBoundsPairDataView, CropIdBoundsPair>::crop_id`.
pub fn crop_id(pair: &CropIdBoundsPair) -> Token {
    pair.crop_id
}

/// `StructTraits<CropIdBoundsPairDataView, CropIdBoundsPair>::bounds`.
pub fn bounds(pair: &CropIdBoundsPair) -> Rect {
    pair.bounds
}

/// `StructTraits<RegionCaptureBoundsDataView, RegionCaptureBounds>::bounds`: the
/// pairs of `capture_bounds`, in the order of its keys.
pub fn region_capture_bounds_pairs(capture_bounds: &RegionCaptureBounds) -> Vec<CropIdBoundsPair> {
    capture_bounds
        .bounds()
        .iter()
        .map(|(crop_id, rect)| CropIdBoundsPair {
            crop_id: *crop_id,
            bounds: *rect,
        })
        .collect()
}

/// `StructTraits<RegionCaptureBoundsDataView, RegionCaptureBounds>::Read`, for
/// the pairs that were read from the message.
///
/// A crop id that comes twice keeps its first rectangle, as `flat_map::emplace`
/// does.
pub fn region_capture_bounds_from_pairs(pairs: &[CropIdBoundsPair]) -> RegionCaptureBounds {
    let mut bounds = BTreeMap::new();
    for pair in pairs {
        bounds.entry(pair.crop_id).or_insert(pair.bounds);
    }
    RegionCaptureBounds::from_map(bounds)
}

/// Converts a mojom rectangle, as `gfx::Rect` reads it.
pub fn rect_from_mojom(rect: &MojomRect) -> Rect {
    Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
}

/// Converts a rectangle to its mojom form, as `gfx::Rect` writes it.
pub fn rect_to_mojom(rect: &Rect) -> MojomRect {
    MojomRect {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

/// `StructTraits<CropIdBoundsPairDataView, CropIdBoundsPair>::Read`.
pub fn crop_id_bounds_pair_from_mojom(pair: &MojomCropIdBoundsPair) -> CropIdBoundsPair {
    CropIdBoundsPair {
        crop_id: Token {
            high: pair.crop_id.high,
            low: pair.crop_id.low,
        },
        bounds: rect_from_mojom(&pair.bounds),
    }
}

/// The mojom form of a [`CropIdBoundsPair`].
pub fn crop_id_bounds_pair_to_mojom(pair: &CropIdBoundsPair) -> MojomCropIdBoundsPair {
    MojomCropIdBoundsPair {
        crop_id: MojomToken {
            high: pair.crop_id.high,
            low: pair.crop_id.low,
        },
        bounds: rect_to_mojom(&pair.bounds),
    }
}

/// `StructTraits<RegionCaptureBoundsDataView, RegionCaptureBounds>::Read` of a
/// whole mojom message.
pub fn region_capture_bounds_from_mojom(m: &MojomRegionCaptureBounds) -> RegionCaptureBounds {
    let pairs: Vec<CropIdBoundsPair> = m
        .bounds
        .iter()
        .map(crop_id_bounds_pair_from_mojom)
        .collect();
    region_capture_bounds_from_pairs(&pairs)
}

/// The mojom form of a whole [`RegionCaptureBounds`].
pub fn region_capture_bounds_to_mojom(
    capture_bounds: &RegionCaptureBounds,
) -> MojomRegionCaptureBounds {
    MojomRegionCaptureBounds {
        bounds: region_capture_bounds_pairs(capture_bounds)
            .iter()
            .map(crop_id_bounds_pair_to_mojom)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(high: u64, low: u64) -> Token {
        Token { high, low }
    }

    #[test]
    fn round_trip_keeps_pairs() {
        let pairs = vec![
            CropIdBoundsPair {
                crop_id: token(1, 2),
                bounds: Rect::from_xywh(10, 20, 30, 40),
            },
            CropIdBoundsPair {
                crop_id: token(3, 4),
                bounds: Rect::from_xywh(-1, 0, 5, 6),
            },
        ];
        let bounds = region_capture_bounds_from_pairs(&pairs);
        let back = region_capture_bounds_pairs(&bounds);
        assert_eq!(back.len(), 2);
        assert_eq!(back[0], pairs[0]);
        assert_eq!(back[1], pairs[1]);
    }

    #[test]
    fn duplicate_crop_id_keeps_first_rect() {
        let pairs = vec![
            CropIdBoundsPair {
                crop_id: token(5, 5),
                bounds: Rect::from_xywh(1, 1, 1, 1),
            },
            CropIdBoundsPair {
                crop_id: token(5, 5),
                bounds: Rect::from_xywh(2, 2, 2, 2),
            },
        ];
        let bounds = region_capture_bounds_from_pairs(&pairs);
        let back = region_capture_bounds_pairs(&bounds);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].bounds, Rect::from_xywh(1, 1, 1, 1));
    }

    #[test]
    fn negative_size_is_clamped_to_zero_on_read() {
        let mojom = MojomCropIdBoundsPair {
            crop_id: MojomToken { high: 7, low: 8 },
            bounds: MojomRect {
                x: 3,
                y: 4,
                width: -9,
                height: 12,
            },
        };
        let pair = crop_id_bounds_pair_from_mojom(&mojom);
        assert_eq!(pair.crop_id, token(7, 8));
        assert_eq!(pair.bounds.width(), 0);
        assert_eq!(pair.bounds.height(), 12);
    }

    #[test]
    fn mojom_message_round_trip() {
        let bounds = region_capture_bounds_from_pairs(&[CropIdBoundsPair {
            crop_id: token(11, 12),
            bounds: Rect::from_xywh(0, 0, 100, 50),
        }]);
        let mojom = region_capture_bounds_to_mojom(&bounds);
        assert_eq!(mojom.bounds.len(), 1);
        assert_eq!(region_capture_bounds_from_mojom(&mojom), bounds);
    }
}
