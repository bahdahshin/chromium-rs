// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/display/renderer_settings.h` and `.cc`.
//!
//! The Linux build has `BUILDFLAG(IS_OZONE)`, so `overlay_strategies` is a field.
//! The `display_id` field is only for macOS, and it is not ported.

use components_viz_s4::overlay_strategy::OverlayStrategy;

/// `RendererSettings::OcclusionCullerSettings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcclusionCullerSettings {
    /// The maximum number of occluding rects to track during occlusion culling.
    pub maximum_occluder_complexity: i32,
    /// The maximum number (exclusive) of quads one draw quad may be split into
    /// during occlusion culling.
    pub quad_split_limit: i32,
    /// The minimum number of fragments that would not be drawn if a quad was
    /// split into multiple quads during occlusion culling.
    pub minimum_fragments_reduced: i32,
    /// The minimum visible quad size to be considered an occluder.
    pub occluder_minium_visible_quad_size: i32,
    /// If true, complex occluders are generated for quads with rounded corners.
    pub generate_complex_occluder_for_rounded_corners: bool,
    /// The minimum size of quads with rounded corners to qualify for generating
    /// complex occluders.
    pub minumum_quad_size_with_rounded_corners: i32,
}

impl Default for OcclusionCullerSettings {
    fn default() -> Self {
        Self {
            maximum_occluder_complexity: 10,
            quad_split_limit: 5,
            minimum_fragments_reduced: 128 * 128,
            occluder_minium_visible_quad_size: 32 * 32,
            generate_complex_occluder_for_rounded_corners: false,
            minumum_quad_size_with_rounded_corners: 128 * 128,
        }
    }
}

/// `RendererSettings`: the settings of the renderer of the display compositor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RendererSettings {
    pub allow_antialiasing: bool,
    pub force_antialiasing: bool,
    pub partial_swap_enabled: bool,
    pub should_clear_root_render_pass: bool,
    pub dont_round_texture_sizes_for_pixel_tests: bool,
    pub auto_resize_output_surface: bool,
    pub requires_alpha_channel: bool,
    pub disable_render_pass_bypassing: bool,
    /// Force render pass backings to allocate shared images without the scanout
    /// usage. The render pass backing will still claim the backing is scanout.
    pub force_non_scanout_backing_for_pixel_tests: bool,
    pub slow_down_compositing_scale_factor: i32,
    pub occlusion_culler_settings: OcclusionCullerSettings,
    /// A list of overlay strategies that should be tried. If the list is empty
    /// then overlays aren't supported.
    pub overlay_strategies: Vec<OverlayStrategy>,
}

impl Default for RendererSettings {
    fn default() -> Self {
        Self {
            allow_antialiasing: true,
            force_antialiasing: false,
            partial_swap_enabled: false,
            should_clear_root_render_pass: true,
            dont_round_texture_sizes_for_pixel_tests: false,
            auto_resize_output_surface: true,
            requires_alpha_channel: false,
            disable_render_pass_bypassing: false,
            force_non_scanout_backing_for_pixel_tests: false,
            slow_down_compositing_scale_factor: 1,
            occlusion_culler_settings: OcclusionCullerSettings::default(),
            overlay_strategies: Vec::new(),
        }
    }
}

/// `DebugRendererSettings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugRendererSettings {
    pub tint_composited_content: bool,
    pub tint_composited_content_modulate: bool,
    pub show_overdraw_feedback: bool,
    pub show_dc_layer_debug_borders: bool,
    pub show_aggregated_damage: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cc_header() {
        let settings = RendererSettings::default();
        assert!(settings.allow_antialiasing);
        assert!(!settings.force_antialiasing);
        assert!(!settings.partial_swap_enabled);
        assert!(settings.should_clear_root_render_pass);
        assert!(settings.auto_resize_output_surface);
        assert_eq!(1, settings.slow_down_compositing_scale_factor);
        assert!(settings.overlay_strategies.is_empty());

        let culler = &settings.occlusion_culler_settings;
        assert_eq!(10, culler.maximum_occluder_complexity);
        assert_eq!(5, culler.quad_split_limit);
        assert_eq!(16_384, culler.minimum_fragments_reduced);
        assert_eq!(1024, culler.occluder_minium_visible_quad_size);
        assert!(!culler.generate_complex_occluder_for_rounded_corners);
        assert_eq!(16_384, culler.minumum_quad_size_with_rounded_corners);
    }

    #[test]
    fn copy_keeps_every_field() {
        let mut settings = RendererSettings {
            force_antialiasing: true,
            ..RendererSettings::default()
        };
        settings.occlusion_culler_settings.quad_split_limit = 9;
        let copy = settings.clone();
        assert_eq!(settings, copy);
        assert!(copy.force_antialiasing);
        assert_eq!(9, copy.occlusion_culler_settings.quad_split_limit);
    }

    #[test]
    fn debug_settings_default_to_off() {
        assert_eq!(
            DebugRendererSettings::default(),
            DebugRendererSettings {
                tint_composited_content: false,
                tint_composited_content_modulate: false,
                show_overdraw_feedback: false,
                show_dc_layer_debug_borders: false,
                show_aggregated_damage: false,
            }
        );
    }
}
