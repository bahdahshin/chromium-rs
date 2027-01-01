// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/debug/layer_tree_debug_state.h` and `.cc`.

/// `cc::DebugBorderType`: the kinds of debug border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum DebugBorderType {
    RenderPass = 0,
    Surface = 1,
    Layer = 2,
}

/// `LAST_DEBUG_BORDER_TYPE`.
pub const LAST_DEBUG_BORDER_TYPE: DebugBorderType = DebugBorderType::Layer;

/// `cc::DebugBorderTypes`: a `std::bitset` with one bit for each border type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugBorderTypes {
    bits: u8,
}

impl DebugBorderTypes {
    /// `test(type)`: true if the bit of `border_type` is set.
    pub fn test(&self, border_type: DebugBorderType) -> bool {
        self.bits & (1 << border_type as u8) != 0
    }

    /// `set(type, value)`.
    pub fn set(&mut self, border_type: DebugBorderType, value: bool) {
        let bit = 1 << border_type as u8;
        if value {
            self.bits |= bit;
        } else {
            self.bits &= !bit;
        }
    }
}

/// `cc::LayerTreeDebugState`: which debug overlays the layer tree shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerTreeDebugState {
    pub debugger_paused: bool,
    pub show_fps_counter: bool,
    pub show_debug_borders: DebugBorderTypes,
    pub show_contentful_paint_rects: bool,
    pub show_layout_shift_regions: bool,
    pub show_paint_rects: bool,
    pub show_property_changed_rects: bool,
    pub show_surface_damage_rects: bool,
    pub show_screen_space_rects: bool,
    pub show_touch_event_handler_rects: bool,
    pub show_wheel_event_handler_rects: bool,
    pub show_scroll_event_handler_rects: bool,
    pub show_main_thread_scroll_hit_test_rects: bool,
    pub show_main_thread_scroll_repaint_rects: bool,
    pub show_raster_inducing_scroll_rects: bool,
    pub show_layer_animation_bounds_rects: bool,
    pub slow_down_raster_scale_factor: i32,
    pub rasterize_only_visible_content: bool,
    /// Set in Blink only, for the performance metrics on the HUD.
    record_rendering_stats: bool,
}

impl LayerTreeDebugState {
    /// `SetRecordRenderingStats(enabled)`.
    pub fn set_record_rendering_stats(&mut self, enabled: bool) {
        self.record_rendering_stats = enabled;
    }

    /// `RecordRenderingStats()`.
    pub fn record_rendering_stats(&self) -> bool {
        self.record_rendering_stats
    }

    /// `ShouldCreateHudLayer()`: a HUD layer draws the debug rects and the HUD.
    pub fn should_create_hud_layer(&self) -> bool {
        self.show_debug_rects() || self.should_draw_hud_info()
    }

    /// `ShowDebugRects()`.
    pub fn show_debug_rects(&self) -> bool {
        self.show_paint_rects
            || self.show_property_changed_rects
            || self.show_surface_damage_rects
            || self.show_screen_space_rects
            || self.show_touch_event_handler_rects
            || self.show_wheel_event_handler_rects
            || self.show_scroll_event_handler_rects
            || self.show_main_thread_scroll_hit_test_rects
            || self.show_main_thread_scroll_repaint_rects
            || self.show_raster_inducing_scroll_rects
            || self.show_layer_animation_bounds_rects
            || self.show_layout_shift_regions
            || self.show_contentful_paint_rects
    }

    /// `ShowMemoryStats()`.
    pub fn show_memory_stats(&self) -> bool {
        self.show_fps_counter
    }

    /// `ShouldDrawHudInfo()`.
    pub fn should_draw_hud_info(&self) -> bool {
        self.show_fps_counter || self.debugger_paused
    }

    /// `TurnOffHudInfoDisplay()`. `debugger_paused` is kept.
    pub fn turn_off_hud_info_display(&mut self) {
        self.show_fps_counter = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_and_rects_follow_the_flags() {
        let mut state = LayerTreeDebugState::default();
        assert!(!state.should_create_hud_layer());
        state.debugger_paused = true;
        assert!(state.should_draw_hud_info());
        assert!(state.should_create_hud_layer());
        assert!(!state.show_debug_rects());
        state.show_layout_shift_regions = true;
        assert!(state.show_debug_rects());
        state.show_fps_counter = true;
        state.turn_off_hud_info_display();
        assert!(!state.show_fps_counter);
        assert!(state.debugger_paused);
    }

    #[test]
    fn border_bits() {
        let mut borders = DebugBorderTypes::default();
        borders.set(DebugBorderType::Surface, true);
        assert!(borders.test(DebugBorderType::Surface));
        assert!(!borders.test(DebugBorderType::Layer));
        borders.set(DebugBorderType::Surface, false);
        assert!(!borders.test(LAST_DEBUG_BORDER_TYPE));
        assert_eq!(borders, DebugBorderTypes::default());
    }

    #[test]
    fn rendering_stats_flag_is_kept() {
        let mut state = LayerTreeDebugState::default();
        state.set_record_rendering_stats(true);
        assert!(state.record_rendering_stats());
        assert_ne!(state, LayerTreeDebugState::default());
    }
}
