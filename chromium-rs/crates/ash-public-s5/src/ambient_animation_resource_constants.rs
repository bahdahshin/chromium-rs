// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/ambient/resources/ambient_animation_resource_constants.h`: the asset
//! names of the ambient animations.

pub const CLIP_BOTTOM_ASSET_ID: &str = "clip_bottom.png";
pub const CLIP_TOP_ASSET_ID: &str = "clip_top.png";
pub const FRAME_IMAGE_1_ASSET_ID: &str = "frame_image_1.png";
pub const FRAME_IMAGE_2_ASSET_ID: &str = "frame_image_2.png";
pub const TREE_SHADOW_ASSET_ID: &str = "tree_shadow.png";
pub const STRING_ASSET_ID: &str = "string.png";
pub const FEEL_THE_BREEZE_NUM_STATIC_ASSETS: usize = 6;
pub const ALL_FEEL_THE_BREEZE_STATIC_ASSETS: [&str; FEEL_THE_BREEZE_NUM_STATIC_ASSETS] = [
    CLIP_BOTTOM_ASSET_ID,
    CLIP_TOP_ASSET_ID,
    FRAME_IMAGE_1_ASSET_ID,
    FRAME_IMAGE_2_ASSET_ID,
    TREE_SHADOW_ASSET_ID,
    STRING_ASSET_ID,
];
pub const SHADOW_A1_ASSET_ID: &str = "shadow_a_1.png";
pub const SHADOW_B1_ASSET_ID: &str = "shadow_b_1.png";
pub const SHADOW_C1_ASSET_ID: &str = "shadow_c_1.png";
pub const SHADOW_D1_ASSET_ID: &str = "shadow_d_1.png";
pub const SHADOW_E1_ASSET_ID: &str = "shadow_e_1.png";
pub const SHADOW_F1_ASSET_ID: &str = "shadow_f_1.png";
pub const SHADOW_G1_ASSET_ID: &str = "shadow_g_1.png";
pub const SHADOW_H1_ASSET_ID: &str = "shadow_h_1.png";
pub const FLOAT_ON_BY_NUM_STATIC_ASSETS: usize = 8;
pub const ALL_FLOAT_ON_BY_STATIC_ASSETS: [&str; FLOAT_ON_BY_NUM_STATIC_ASSETS] = [
    SHADOW_A1_ASSET_ID,
    SHADOW_B1_ASSET_ID,
    SHADOW_C1_ASSET_ID,
    SHADOW_D1_ASSET_ID,
    SHADOW_E1_ASSET_ID,
    SHADOW_F1_ASSET_ID,
    SHADOW_G1_ASSET_ID,
    SHADOW_H1_ASSET_ID,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_asset_lists_hold_every_asset_in_order() {
        assert_eq!(ALL_FEEL_THE_BREEZE_STATIC_ASSETS.len(), 6);
        assert_eq!(ALL_FEEL_THE_BREEZE_STATIC_ASSETS[0], "clip_bottom.png");
        assert_eq!(ALL_FEEL_THE_BREEZE_STATIC_ASSETS[5], "string.png");
        assert_eq!(ALL_FLOAT_ON_BY_STATIC_ASSETS.len(), 8);
        assert_eq!(ALL_FLOAT_ON_BY_STATIC_ASSETS[0], "shadow_a_1.png");
        assert_eq!(ALL_FLOAT_ON_BY_STATIC_ASSETS[7], "shadow_h_1.png");
    }
}
