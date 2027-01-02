// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the constants of `ui/gtk/gtk_types.h`.
//!
//! The header gives GTK's opaque C types and mirrors some GTK values. Only the
//! values are ported. The GTK types are pointers that this port never reads,
//! so they are not ported.

/// `GskRenderNodeType` of GTK 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum GskRenderNodeType {
    NotARenderNode = 0,
    ContainerNode = 1,
    CairoNode = 2,
    ColorNode = 3,
    LinearGradientNode = 4,
    RepeatingLinearGradientNode = 5,
    RadialGradientNode = 6,
    RepeatingRadialGradientNode = 7,
    ConicGradientNode = 8,
    BorderNode = 9,
    TextureNode = 10,
    InsetShadowNode = 11,
    OutsetShadowNode = 12,
    TransformNode = 13,
    OpacityNode = 14,
    ColorMatrixNode = 15,
    RepeatNode = 16,
    ClipNode = 17,
    RoundedClipNode = 18,
    ShadowNode = 19,
    BlendNode = 20,
    CrossFadeNode = 21,
    TextNode = 22,
    BlurNode = 23,
    DebugNode = 24,
    GlShaderNode = 25,
    TextureScaleNode = 26,
    MaskNode = 27,
    FillNode = 28,
    StrokeNode = 29,
    SubsurfaceNode = 30,
}

/// `GSK_RENDER_NODE_MAX_VALUE`: the last value of `GskRenderNodeType`.
pub const GSK_RENDER_NODE_MAX_VALUE: i32 = GskRenderNodeType::SubsurfaceNode as i32;

/// `GDK_MEMORY_B8G8R8A8`, the value 3 of `GdkMemoryFormat`.
pub const GDK_MEMORY_B8G8R8A8: i32 = 3;

/// `GTK_STATE_FLAG_FOCUS_WITHIN`, the bit 1 << 14 of GTK 3.
pub const GTK_STATE_FLAG_FOCUS_WITHIN: u32 = 1 << 14;

/// `GTK_ICON_LOOKUP_USE_BUILTIN` of GTK 4.
pub const GTK_ICON_LOOKUP_USE_BUILTIN: i32 = 1 << 2;

/// `GTK_ICON_LOOKUP_GENERIC_FALLBACK` of GTK 4.
pub const GTK_ICON_LOOKUP_GENERIC_FALLBACK: i32 = 1 << 3;

/// `GTK_ICON_LOOKUP_FORCE_SIZE` of GTK 4.
pub const GTK_ICON_LOOKUP_FORCE_SIZE: i32 = 1 << 4;

/// `GTK_WINDOW_TOPLEVEL` of GTK 4, the value 0 of `GtkWindowType`.
pub const GTK_WINDOW_TOPLEVEL: i32 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_header() {
        assert_eq!(GSK_RENDER_NODE_MAX_VALUE, 30);
        assert_eq!(GskRenderNodeType::ColorNode as i32, 3);
        assert_eq!(GTK_STATE_FLAG_FOCUS_WITHIN, 16384);
        assert_eq!(GTK_ICON_LOOKUP_FORCE_SIZE, 16);
        assert_eq!(GDK_MEMORY_B8G8R8A8, 3);
        assert_eq!(GTK_WINDOW_TOPLEVEL, 0);
    }
}
