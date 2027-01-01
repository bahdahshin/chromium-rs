// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/compositor/layer_type.h` and `.cc`.

/// `ui::LayerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LayerType {
    /// A layer that has no onscreen representation. Its children are still
    /// drawn.
    LayerNotDrawn = 0,
    /// A layer that has a texture.
    LayerTextured = 1,
    /// A layer that is drawn as a single color.
    LayerSolidColor = 2,
    /// A layer based on the NinePatchLayer class.
    LayerNinePatch = 3,
    /// A layer based on the SurfaceLayer class.
    LayerSurface = 4,
    /// A layer that has an external texture.
    LayerWithExternalTexture = 5,
}

/// `ui::LayerTypeToString`.
pub fn layer_type_to_string(layer_type: LayerType) -> &'static str {
    match layer_type {
        LayerType::LayerNotDrawn => "not_drawn",
        LayerType::LayerTextured => "textured",
        LayerType::LayerSolidColor => "solid_color",
        LayerType::LayerNinePatch => "nine_patch",
        LayerType::LayerSurface => "surface",
        LayerType::LayerWithExternalTexture => "with_external_texture",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values() {
        assert_eq!(layer_type_to_string(LayerType::LayerNotDrawn), "not_drawn");
        assert_eq!(
            layer_type_to_string(LayerType::LayerWithExternalTexture),
            "with_external_texture"
        );
        assert_eq!(LayerType::LayerSurface as i32, 4);
    }
}
