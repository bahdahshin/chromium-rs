// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/mojom/layer_tree_debug_state_mojom_traits.h`.
//!
//! The generated `cc::mojom::LayerTreeDebugStateDataView` and `mojo::StructTraits`
//! are not in `chromium-mojom`. The data view is the trait
//! [`LayerTreeDebugStateDataView`], which the generated code implements. The
//! getters of `StructTraits` are the functions of [`struct_traits`].

use crate::layer_tree_debug_state::{DebugBorderType, LayerTreeDebugState};

/// The reading side of `cc::mojom::LayerTreeDebugStateDataView`: one getter
/// for each field.
pub trait LayerTreeDebugStateDataView {
    fn debugger_paused(&self) -> bool;
    fn show_fps_counter(&self) -> bool;
    fn show_render_pass_borders(&self) -> bool;
    fn show_surface_borders(&self) -> bool;
    fn show_layer_borders(&self) -> bool;
    fn show_layout_shift_regions(&self) -> bool;
    fn show_paint_rects(&self) -> bool;
    fn show_contentful_paint_rects(&self) -> bool;
    fn show_property_changed_rects(&self) -> bool;
    fn show_surface_damage_rects(&self) -> bool;
    fn show_screen_space_rects(&self) -> bool;
    fn show_touch_event_handler_rects(&self) -> bool;
    fn show_wheel_event_handler_rects(&self) -> bool;
    fn show_scroll_event_handler_rects(&self) -> bool;
    fn show_main_thread_scroll_hit_test_rects(&self) -> bool;
    fn show_main_thread_scroll_repaint_rects(&self) -> bool;
    fn show_raster_inducing_scroll_rects(&self) -> bool;
    fn show_layer_animation_bounds_rects(&self) -> bool;
    fn slow_down_raster_scale_factor(&self) -> i32;
    fn rasterize_only_visible_content(&self) -> bool;
    fn record_rendering_stats(&self) -> bool;
}

/// The `StructTraits` getters: each reads one field of the state.
pub mod struct_traits {
    use super::*;

    pub fn debugger_paused(state: &LayerTreeDebugState) -> bool {
        state.debugger_paused
    }
    pub fn show_fps_counter(state: &LayerTreeDebugState) -> bool {
        state.show_fps_counter
    }
    pub fn show_render_pass_borders(state: &LayerTreeDebugState) -> bool {
        state.show_debug_borders.test(DebugBorderType::RenderPass)
    }
    pub fn show_surface_borders(state: &LayerTreeDebugState) -> bool {
        state.show_debug_borders.test(DebugBorderType::Surface)
    }
    pub fn show_layer_borders(state: &LayerTreeDebugState) -> bool {
        state.show_debug_borders.test(DebugBorderType::Layer)
    }
    pub fn show_contentful_paint_rects(state: &LayerTreeDebugState) -> bool {
        state.show_contentful_paint_rects
    }
    pub fn show_layout_shift_regions(state: &LayerTreeDebugState) -> bool {
        state.show_layout_shift_regions
    }
    pub fn show_paint_rects(state: &LayerTreeDebugState) -> bool {
        state.show_paint_rects
    }
    pub fn show_property_changed_rects(state: &LayerTreeDebugState) -> bool {
        state.show_property_changed_rects
    }
    pub fn show_surface_damage_rects(state: &LayerTreeDebugState) -> bool {
        state.show_surface_damage_rects
    }
    pub fn show_screen_space_rects(state: &LayerTreeDebugState) -> bool {
        state.show_screen_space_rects
    }
    pub fn show_touch_event_handler_rects(state: &LayerTreeDebugState) -> bool {
        state.show_touch_event_handler_rects
    }
    pub fn show_wheel_event_handler_rects(state: &LayerTreeDebugState) -> bool {
        state.show_wheel_event_handler_rects
    }
    pub fn show_scroll_event_handler_rects(state: &LayerTreeDebugState) -> bool {
        state.show_scroll_event_handler_rects
    }
    pub fn show_main_thread_scroll_hit_test_rects(state: &LayerTreeDebugState) -> bool {
        state.show_main_thread_scroll_hit_test_rects
    }
    pub fn show_main_thread_scroll_repaint_rects(state: &LayerTreeDebugState) -> bool {
        state.show_main_thread_scroll_repaint_rects
    }
    pub fn show_raster_inducing_scroll_rects(state: &LayerTreeDebugState) -> bool {
        state.show_raster_inducing_scroll_rects
    }
    pub fn show_layer_animation_bounds_rects(state: &LayerTreeDebugState) -> bool {
        state.show_layer_animation_bounds_rects
    }
    pub fn slow_down_raster_scale_factor(state: &LayerTreeDebugState) -> i32 {
        state.slow_down_raster_scale_factor
    }
    pub fn rasterize_only_visible_content(state: &LayerTreeDebugState) -> bool {
        state.rasterize_only_visible_content
    }
    pub fn record_rendering_stats(state: &LayerTreeDebugState) -> bool {
        state.record_rendering_stats()
    }

    /// `StructTraits::Read`. A negative `slow_down_raster_scale_factor` is
    /// rejected, and `out` is then not changed. Returns true on success.
    pub fn read(data: &impl LayerTreeDebugStateDataView, out: &mut LayerTreeDebugState) -> bool {
        if data.slow_down_raster_scale_factor() < 0 {
            return false;
        }
        out.debugger_paused = data.debugger_paused();
        out.show_fps_counter = data.show_fps_counter();
        out.show_debug_borders
            .set(DebugBorderType::RenderPass, data.show_render_pass_borders());
        out.show_debug_borders
            .set(DebugBorderType::Surface, data.show_surface_borders());
        out.show_debug_borders
            .set(DebugBorderType::Layer, data.show_layer_borders());
        out.show_layout_shift_regions = data.show_layout_shift_regions();
        out.show_paint_rects = data.show_paint_rects();
        out.show_contentful_paint_rects = data.show_contentful_paint_rects();
        out.show_property_changed_rects = data.show_property_changed_rects();
        out.show_surface_damage_rects = data.show_surface_damage_rects();
        out.show_screen_space_rects = data.show_screen_space_rects();
        out.show_touch_event_handler_rects = data.show_touch_event_handler_rects();
        out.show_wheel_event_handler_rects = data.show_wheel_event_handler_rects();
        out.show_scroll_event_handler_rects = data.show_scroll_event_handler_rects();
        out.show_main_thread_scroll_hit_test_rects = data.show_main_thread_scroll_hit_test_rects();
        out.show_main_thread_scroll_repaint_rects = data.show_main_thread_scroll_repaint_rects();
        out.show_raster_inducing_scroll_rects = data.show_raster_inducing_scroll_rects();
        out.show_layer_animation_bounds_rects = data.show_layer_animation_bounds_rects();
        out.slow_down_raster_scale_factor = data.slow_down_raster_scale_factor();
        out.rasterize_only_visible_content = data.rasterize_only_visible_content();
        out.set_record_rendering_stats(data.record_rendering_stats());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data view with the values of `state`, except the scale factor.
    struct View {
        state: LayerTreeDebugState,
        scale: i32,
    }

    impl LayerTreeDebugStateDataView for View {
        fn debugger_paused(&self) -> bool {
            struct_traits::debugger_paused(&self.state)
        }
        fn show_fps_counter(&self) -> bool {
            struct_traits::show_fps_counter(&self.state)
        }
        fn show_render_pass_borders(&self) -> bool {
            struct_traits::show_render_pass_borders(&self.state)
        }
        fn show_surface_borders(&self) -> bool {
            struct_traits::show_surface_borders(&self.state)
        }
        fn show_layer_borders(&self) -> bool {
            struct_traits::show_layer_borders(&self.state)
        }
        fn show_layout_shift_regions(&self) -> bool {
            self.state.show_layout_shift_regions
        }
        fn show_paint_rects(&self) -> bool {
            self.state.show_paint_rects
        }
        fn show_contentful_paint_rects(&self) -> bool {
            self.state.show_contentful_paint_rects
        }
        fn show_property_changed_rects(&self) -> bool {
            self.state.show_property_changed_rects
        }
        fn show_surface_damage_rects(&self) -> bool {
            self.state.show_surface_damage_rects
        }
        fn show_screen_space_rects(&self) -> bool {
            self.state.show_screen_space_rects
        }
        fn show_touch_event_handler_rects(&self) -> bool {
            self.state.show_touch_event_handler_rects
        }
        fn show_wheel_event_handler_rects(&self) -> bool {
            self.state.show_wheel_event_handler_rects
        }
        fn show_scroll_event_handler_rects(&self) -> bool {
            self.state.show_scroll_event_handler_rects
        }
        fn show_main_thread_scroll_hit_test_rects(&self) -> bool {
            self.state.show_main_thread_scroll_hit_test_rects
        }
        fn show_main_thread_scroll_repaint_rects(&self) -> bool {
            self.state.show_main_thread_scroll_repaint_rects
        }
        fn show_raster_inducing_scroll_rects(&self) -> bool {
            self.state.show_raster_inducing_scroll_rects
        }
        fn show_layer_animation_bounds_rects(&self) -> bool {
            self.state.show_layer_animation_bounds_rects
        }
        fn slow_down_raster_scale_factor(&self) -> i32 {
            self.scale
        }
        fn rasterize_only_visible_content(&self) -> bool {
            self.state.rasterize_only_visible_content
        }
        fn record_rendering_stats(&self) -> bool {
            self.state.record_rendering_stats()
        }
    }

    #[test]
    fn read_round_trips_the_fields() {
        let mut state = LayerTreeDebugState::default();
        state.debugger_paused = true;
        state.show_paint_rects = true;
        state.slow_down_raster_scale_factor = 3;
        state.show_debug_borders.set(DebugBorderType::Layer, true);
        state.set_record_rendering_stats(true);
        let view = View {
            state: state.clone(),
            scale: 3,
        };
        let mut out = LayerTreeDebugState::default();
        assert!(struct_traits::read(&view, &mut out));
        assert_eq!(out, state);
        assert!(struct_traits::show_layer_borders(&out));
        assert!(!struct_traits::show_surface_borders(&out));
    }

    #[test]
    fn negative_scale_is_rejected_and_out_is_unchanged() {
        let mut state = LayerTreeDebugState::default();
        state.show_fps_counter = true;
        let view = View { state, scale: -1 };
        let mut out = LayerTreeDebugState::default();
        assert!(!struct_traits::read(&view, &mut out));
        assert_eq!(out, LayerTreeDebugState::default());
    }
}
