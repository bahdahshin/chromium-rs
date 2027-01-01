// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/debug/debug_colors.h` and `cc/debug/debug_colors.cc`.
//!
//! Every function of `DebugColors` is here, with the same values and the same
//! expressions. The colours are `Color4f`, the widths are `i32`.

use third_party_api::skia::Color4f;

/// `DebugColors`. The C++ class cannot be constructed (`DebugColors() = delete`),
/// so it is an uninhabited enum with associated functions.
pub enum DebugColors {}

/// `DebugColors::kFadeSteps`.
pub const FADE_STEPS: i32 = 50;

/// `Scale` of the C++ file: `width * device_scale_factor`, in float.
fn scale(width: f32, device_scale_factor: f32) -> f32 {
    width * device_scale_factor
}

/// `FadedGreen` of the C++ file. The step must be in `0..=FADE_STEPS`.
fn faded_green(initial_value: i32, step: i32) -> Color4f {
    debug_assert!(step >= 0);
    debug_assert!(step <= FADE_STEPS);
    let value = step * initial_value / FADE_STEPS;
    Color4f {
        r: 0.0,
        g: 195.0 / 255.0,
        b: 0.0,
        a: value as f32 / 255.0,
    }
}

/// `FadedOrange` of the C++ file. The step must be in `0..=FADE_STEPS`.
fn faded_orange(initial_value: i32, step: i32) -> Color4f {
    debug_assert!(step >= 0);
    debug_assert!(step <= FADE_STEPS);
    let value = step * initial_value / FADE_STEPS;
    Color4f {
        r: 1.0,
        g: 140.0 / 255.0,
        b: 0.0,
        a: value as f32 / 255.0,
    }
}

/// `FadedBlue` of the C++ file. The step must be in `0..=FADE_STEPS`.
fn faded_blue(initial_value: i32, step: i32) -> Color4f {
    debug_assert!(step >= 0);
    debug_assert!(step <= FADE_STEPS);
    let value = step * initial_value / FADE_STEPS;
    Color4f {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: value as f32 / 255.0,
    }
}

/// `DebugColors::TintCompositedContentColorTransformMatrix`: a 4x4 matrix.
const TINT_COMPOSITED_CONTENT_COLOR_TRANSFORM_MATRIX: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.3, 0.7, 0.0, 0.0, 0.3, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 1.0,
];

impl DebugColors {
    /// `DebugColors::TiledContentLayerBorderColor`.
    pub fn tiled_content_layer_border_color() -> Color4f {
        Color4f {
            r: 1.0,
            g: 0.5,
            b: 0.0,
            a: 0.5,
        }
    }
    /// `DebugColors::TiledContentLayerBorderWidth`.
    pub fn tiled_content_layer_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::ImageLayerBorderColor`.
    pub fn image_layer_border_color() -> Color4f {
        Color4f {
            r: 0.5,
            g: 0.5,
            b: 0.0,
            a: 0.5,
        }
    }
    /// `DebugColors::ImageLayerBorderWidth`.
    pub fn image_layer_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::ContentLayerBorderColor`.
    pub fn content_layer_border_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 0.5,
            b: 32.0 / 255.0,
            a: 0.5,
        }
    }
    /// `DebugColors::ContentLayerBorderWidth`.
    pub fn content_layer_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::ContainerLayerBorderColor`.
    pub fn container_layer_border_color() -> Color4f {
        Color4f {
            r: 1.0,
            g: 1.0,
            b: 0.0,
            a: 0.75,
        }
    }
    /// `DebugColors::ContainerLayerBorderWidth`.
    pub fn container_layer_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::SurfaceLayerBorderColor`.
    pub fn surface_layer_border_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 1.0,
            b: 136.0 / 255.0,
            a: 0.5,
        }
    }
    /// `DebugColors::SurfaceLayerBorderWidth`.
    pub fn surface_layer_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::SurfaceBorderColor`.
    pub fn surface_border_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 100.0 / 255.0,
        }
    }
    /// `DebugColors::SurfaceBorderWidth`.
    pub fn surface_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::HighResTileBorderColor`.
    pub fn high_res_tile_border_color() -> Color4f {
        Color4f {
            r: 80.0 / 255.0,
            g: 200.0 / 255.0,
            b: 200.0 / 255.0,
            a: 100.0 / 255.0,
        }
    }
    /// `DebugColors::HighResTileBorderWidth`.
    pub fn high_res_tile_border_width(device_scale_factor: f32) -> i32 {
        scale(1.0, device_scale_factor) as i32
    }
    /// `DebugColors::AboveHighResTileBorderColor`.
    pub fn above_high_res_tile_border_color() -> Color4f {
        Color4f {
            r: 239.0 / 255.0,
            g: 231.0 / 255.0,
            b: 20.0 / 255.0,
            a: 100.0 / 255.0,
        }
    }
    /// `DebugColors::AboveHighResTileBorderWidth`.
    pub fn above_high_res_tile_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::BelowHighResTileBorderColor`.
    pub fn below_high_res_tile_border_color() -> Color4f {
        Color4f {
            r: 93.0 / 255.0,
            g: 186.0 / 255.0,
            b: 18.0 / 255.0,
            a: 100.0 / 255.0,
        }
    }
    /// `DebugColors::BelowHighResTileBorderWidth`.
    pub fn below_high_res_tile_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::MissingTileBorderColor`.
    pub fn missing_tile_border_color() -> Color4f {
        Color4f {
            r: 0.25,
            g: 0.25,
            b: 0.0,
            a: 0.25,
        }
    }
    /// `DebugColors::MissingTileBorderWidth`.
    pub fn missing_tile_border_width(device_scale_factor: f32) -> i32 {
        scale(1.0, device_scale_factor) as i32
    }
    /// `DebugColors::SolidColorTileBorderColor`.
    pub fn solid_color_tile_border_color() -> Color4f {
        Color4f {
            r: 0.5,
            g: 0.5,
            b: 0.5,
            a: 0.5,
        }
    }
    /// `DebugColors::SolidColorTileBorderWidth`.
    pub fn solid_color_tile_border_width(device_scale_factor: f32) -> i32 {
        scale(1.0, device_scale_factor) as i32
    }
    /// `DebugColors::OOMTileBorderColor`.
    pub fn oom_tile_border_color() -> Color4f {
        Color4f {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 100.0 / 255.0,
        }
    }
    /// `DebugColors::OOMTileBorderWidth`.
    pub fn oom_tile_border_width(device_scale_factor: f32) -> i32 {
        scale(1.0, device_scale_factor) as i32
    }
    /// `DebugColors::DirectPictureBorderColor`.
    pub fn direct_picture_border_color() -> Color4f {
        Color4f {
            r: 127.0 / 255.0,
            g: 1.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::DirectPictureBorderWidth`.
    pub fn direct_picture_border_width(device_scale_factor: f32) -> i32 {
        scale(1.0, device_scale_factor) as i32
    }
    /// `DebugColors::TintCompositedContentColorTransformMatrix`.
    pub fn tint_composited_content_color_transform_matrix() -> &'static [f32; 16] {
        &TINT_COMPOSITED_CONTENT_COLOR_TRANSFORM_MATRIX
    }
    /// `DebugColors::CompressedTileBorderColor`.
    pub fn compressed_tile_border_color() -> Color4f {
        Color4f {
            r: 20.0 / 255.0,
            g: 20.0 / 255.0,
            b: 240.0 / 255.0,
            a: 100.0 / 255.0,
        }
    }
    /// `DebugColors::CompressedTileBorderWidth`.
    pub fn compressed_tile_border_width(device_scale_factor: f32) -> i32 {
        scale(2.0, device_scale_factor) as i32
    }
    /// `DebugColors::DefaultCheckerboardColor`.
    pub fn default_checkerboard_color() -> Color4f {
        Color4f {
            r: 241.0 / 255.0,
            g: 241.0 / 255.0,
            b: 241.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::InvalidatedTileCheckerboardColor`.
    pub fn invalidated_tile_checkerboard_color() -> Color4f {
        Color4f {
            r: 0.5,
            g: 200.0 / 255.0,
            b: 245.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::EvictedTileCheckerboardColor`.
    pub fn evicted_tile_checkerboard_color() -> Color4f {
        Color4f {
            r: 1.0,
            g: 200.0 / 255.0,
            b: 200.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::PaintRectBorderColor`.
    pub fn paint_rect_border_color(step: i32) -> Color4f {
        faded_green(255, step)
    }
    /// `DebugColors::PaintRectBorderWidth`.
    pub fn paint_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::PaintRectFillColor`.
    pub fn paint_rect_fill_color(step: i32) -> Color4f {
        faded_green(60, step)
    }
    /// `DebugColors::LayoutShiftRectBorderColor`.
    pub fn layout_shift_rect_border_color(step: i32) -> Color4f {
        faded_blue(255, step)
    }
    /// `DebugColors::LayoutShiftRectBorderWidth`.
    pub fn layout_shift_rect_border_width() -> i32 {
        0
    }
    /// `DebugColors::LayoutShiftRectFillColor`.
    pub fn layout_shift_rect_fill_color(step: i32) -> Color4f {
        faded_blue(60, step)
    }
    /// `DebugColors::InteractionContentfulPaintRectBorderColor`.
    pub fn interaction_contentful_paint_rect_border_color(step: i32) -> Color4f {
        faded_orange(255, step)
    }
    /// `DebugColors::InteractionContentfulPaintRectBorderWidth`.
    pub fn interaction_contentful_paint_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::InteractionContentfulPaintRectFillColor`.
    pub fn interaction_contentful_paint_rect_fill_color(step: i32) -> Color4f {
        faded_orange(60, step)
    }
    /// `DebugColors::NavigationContentfulPaintRectBorderColor`.
    pub fn navigation_contentful_paint_rect_border_color(step: i32) -> Color4f {
        faded_green(255, step)
    }
    /// `DebugColors::NavigationContentfulPaintRectBorderWidth`.
    pub fn navigation_contentful_paint_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::NavigationContentfulPaintRectFillColor`.
    pub fn navigation_contentful_paint_rect_fill_color(step: i32) -> Color4f {
        faded_green(60, step)
    }
    /// `DebugColors::PropertyChangedRectBorderColor`.
    pub fn property_changed_rect_border_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 1.0,
        }
    }
    /// `DebugColors::PropertyChangedRectBorderWidth`.
    pub fn property_changed_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::PropertyChangedRectFillColor`.
    pub fn property_changed_rect_fill_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::SurfaceDamageRectBorderColor`.
    pub fn surface_damage_rect_border_color() -> Color4f {
        Color4f {
            r: 200.0 / 255.0,
            g: 100.0 / 255.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::SurfaceDamageRectBorderWidth`.
    pub fn surface_damage_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::SurfaceDamageRectFillColor`.
    pub fn surface_damage_rect_fill_color() -> Color4f {
        Color4f {
            r: 200.0 / 255.0,
            g: 100.0 / 255.0,
            b: 0.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::ScreenSpaceLayerRectBorderColor`.
    pub fn screen_space_layer_rect_border_color() -> Color4f {
        Color4f {
            r: 100.0 / 255.0,
            g: 200.0 / 255.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::ScreenSpaceLayerRectBorderWidth`.
    pub fn screen_space_layer_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::ScreenSpaceLayerRectFillColor`.
    pub fn screen_space_layer_rect_fill_color() -> Color4f {
        Color4f {
            r: 100.0 / 255.0,
            g: 200.0 / 255.0,
            b: 0.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::TouchEventHandlerRectBorderColor`.
    pub fn touch_event_handler_rect_border_color() -> Color4f {
        Color4f {
            r: 239.0 / 255.0,
            g: 229.0 / 255.0,
            b: 60.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::TouchEventHandlerRectBorderWidth`.
    pub fn touch_event_handler_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::TouchEventHandlerRectFillColor`.
    pub fn touch_event_handler_rect_fill_color() -> Color4f {
        Color4f {
            r: 239.0 / 255.0,
            g: 229.0 / 255.0,
            b: 60.0 / 255.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::WheelEventHandlerRectBorderColor`.
    pub fn wheel_event_handler_rect_border_color() -> Color4f {
        Color4f {
            r: 189.0 / 255.0,
            g: 209.0 / 255.0,
            b: 57.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::WheelEventHandlerRectBorderWidth`.
    pub fn wheel_event_handler_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::WheelEventHandlerRectFillColor`.
    pub fn wheel_event_handler_rect_fill_color() -> Color4f {
        Color4f {
            r: 189.0 / 255.0,
            g: 209.0 / 255.0,
            b: 57.0 / 255.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::ScrollEventHandlerRectBorderColor`.
    pub fn scroll_event_handler_rect_border_color() -> Color4f {
        Color4f {
            r: 24.0 / 255.0,
            g: 167.0 / 255.0,
            b: 181.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::ScrollEventHandlerRectBorderWidth`.
    pub fn scroll_event_handler_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::ScrollEventHandlerRectFillColor`.
    pub fn scroll_event_handler_rect_fill_color() -> Color4f {
        Color4f {
            r: 24.0 / 255.0,
            g: 167.0 / 255.0,
            b: 181.0 / 255.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::MainThreadScrollHitTestRectBorderColor`.
    pub fn main_thread_scroll_hit_test_rect_border_color() -> Color4f {
        Color4f {
            r: 238.0 / 255.0,
            g: 163.0 / 255.0,
            b: 59.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::MainThreadScrollHitTestRectBorderWidth`.
    pub fn main_thread_scroll_hit_test_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::MainThreadScrollHitTestRectFillColor`.
    pub fn main_thread_scroll_hit_test_rect_fill_color() -> Color4f {
        Color4f {
            r: 238.0 / 255.0,
            g: 163.0 / 255.0,
            b: 59.0 / 255.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::MainThreadScrollRepaintRectBorderColor`.
    pub fn main_thread_scroll_repaint_rect_border_color() -> Color4f {
        Color4f {
            r: 200.0 / 255.0,
            g: 100.0 / 255.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::MainThreadScrollRepaintRectBorderWidth`.
    pub fn main_thread_scroll_repaint_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::MainThreadScrollRepaintRectFillColor`.
    pub fn main_thread_scroll_repaint_rect_fill_color() -> Color4f {
        Color4f {
            r: 200.0 / 255.0,
            g: 100.0 / 255.0,
            b: 0.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::RasterInducingScrollRectBorderColor`.
    pub fn raster_inducing_scroll_rect_border_color() -> Color4f {
        Color4f {
            r: 200.0 / 255.0,
            g: 100.0 / 255.0,
            b: 0.0,
            a: 0.5,
        }
    }
    /// `DebugColors::RasterInducingScrollRectBorderWidth`.
    pub fn raster_inducing_scroll_rect_border_width() -> i32 {
        2
    }
    /// `DebugColors::RasterInducingScrollRectFillColor`.
    pub fn raster_inducing_scroll_rect_fill_color() -> Color4f {
        Color4f {
            r: 200.0 / 255.0,
            g: 100.0 / 255.0,
            b: 0.0,
            a: 15.0 / 255.0,
        }
    }
    /// `DebugColors::LayerAnimationBoundsBorderColor`.
    pub fn layer_animation_bounds_border_color() -> Color4f {
        Color4f {
            r: 112.0 / 255.0,
            g: 229.0 / 255.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::LayerAnimationBoundsBorderWidth`.
    pub fn layer_animation_bounds_border_width() -> i32 {
        2
    }
    /// `DebugColors::LayerAnimationBoundsFillColor`.
    pub fn layer_animation_bounds_fill_color() -> Color4f {
        Color4f {
            r: 112.0 / 255.0,
            g: 229.0 / 255.0,
            b: 0.0,
            a: 30.0 / 255.0,
        }
    }
    /// `DebugColors::PictureBorderColor`.
    pub fn picture_border_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 0.0,
            b: 200.0 / 255.0,
            a: 100.0 / 255.0,
        }
    }
    /// `DebugColors::HUDBackgroundColor`.
    pub fn hud_background_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 217.0 / 255.0,
        }
    }
    /// `DebugColors::HUDSeparatorLineColor`.
    pub fn hud_separator_line_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 1.0,
            b: 0.0,
            a: 0.25,
        }
    }
    /// `DebugColors::HUDIndicatorLineColor`. `SkColors::kYellow` of Skia, whose header is not in the source tree.
    pub fn hud_indicator_line_color() -> Color4f {
        Color4f {
            r: 1.0,
            g: 1.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::HUDTitleColor`.
    pub fn hud_title_color() -> Color4f {
        Color4f {
            r: 232.0 / 255.0,
            g: 232.0 / 255.0,
            b: 232.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::PlatformLayerTreeTextColor`. `SkColors::kRed` of Skia, whose header is not in the source tree.
    pub fn platform_layer_tree_text_color() -> Color4f {
        Color4f {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::FPSDisplayTextAndGraphColor`. `SkColors::kGreen` of Skia, whose header is not in the source tree.
    pub fn fps_display_text_and_graph_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 1.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::FPSDisplayDroppedFrame`.
    pub fn fps_display_dropped_frame() -> Color4f {
        Color4f {
            r: 202.0 / 255.0,
            g: 91.0 / 255.0,
            b: 29.0 / 255.0,
            a: 1.0,
        }
    }
    /// `DebugColors::FPSDisplayMissedFrame`.
    pub fn fps_display_missed_frame() -> Color4f {
        Color4f {
            r: 1.0,
            g: 245.0 / 255.0,
            b: 0.0,
            a: 1.0,
        }
    }
    /// `DebugColors::FPSDisplaySuccessfulFrame`.
    pub fn fps_display_successful_frame() -> Color4f {
        Color4f {
            r: 174.0 / 255.0,
            g: 221.0 / 255.0,
            b: 1.0,
            a: 191.0 / 255.0,
        }
    }
    /// `DebugColors::MemoryDisplayTextColor`. `SkColors::kCyan` of Skia, whose header is not in the source tree.
    pub fn memory_display_text_color() -> Color4f {
        Color4f {
            r: 0.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        }
    }
    /// `DebugColors::PaintTimeDisplayTextAndGraphColor`.
    pub fn paint_time_display_text_and_graph_color() -> Color4f {
        Color4f {
            r: 75.0 / 255.0,
            g: 155.0 / 255.0,
            b: 55.0 / 255.0,
            a: 1.0,
        }
    }
}
