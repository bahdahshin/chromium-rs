// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/slim/damage_data.h` and `.cc`: damage data of layers and render passes.

use std::collections::HashMap;

use ui_gfx_s2::geometry::Rect;

/// `DamageData`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageData {
    /// If something that could have caused the content of the layer or render
    /// pass to change or shift.
    pub property_changed: bool,
    /// The visible rect of a layer or render pass in the target space. This may
    /// be affected by occlusion, but should not be affected by damage since it
    /// is used to compute damage.
    pub visible_rect_in_target: Rect,
}

impl DamageData {
    /// `DamageData(bool property_changed, gfx::Rect visible_rect_in_target)`.
    pub fn new(property_changed: bool, visible_rect_in_target: Rect) -> Self {
        Self {
            property_changed,
            visible_rect_in_target,
        }
    }
}

impl Default for DamageData {
    /// The C++ default constructor: `property_changed` is true and the rect is
    /// empty.
    fn default() -> Self {
        Self {
            property_changed: true,
            visible_rect_in_target: Rect::default(),
        }
    }
}

/// `RenderPassDamageData`: pairs of render pass id and damage.
pub type RenderPassDamageData = Vec<(i32, DamageData)>;

/// `FrameDamageData`.
pub type FrameDamageData = HashMap<u64, RenderPassDamageData>;

/// `SortRenderPassDamageData`. Sorts by id, keeps the first entry of each id,
/// as `base::flat_map` does when it is built from a vector.
pub fn sort_render_pass_damage_data(data: &mut RenderPassDamageData) {
    data.sort_by_key(|(id, _)| *id);
    data.dedup_by_key(|(id, _)| *id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_orders_by_id_and_keeps_first_of_duplicates() {
        let a = DamageData::new(false, Rect::from_xywh(1, 2, 3, 4));
        let b = DamageData::new(true, Rect::from_xywh(5, 6, 7, 8));
        let c = DamageData::default();
        let mut data: RenderPassDamageData = vec![(3, a), (1, b), (3, c)];
        sort_render_pass_damage_data(&mut data);
        assert_eq!(data, vec![(1, b), (3, a)]);
    }

    #[test]
    fn default_is_changed_and_empty() {
        let d = DamageData::default();
        assert!(d.property_changed);
        assert!(d.visible_rect_in_target.is_empty());
    }
}
