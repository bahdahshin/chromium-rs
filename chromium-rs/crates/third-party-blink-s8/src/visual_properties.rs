// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/widget/visual_properties.h`: the
//! properties of a widget that the browser sends to the renderer.
//!
//! The C++ `operator==` is the `PartialEq` derive, which compares every field.
//! The copy constructor and the assignment are `Clone`.

use chromium_mojom::cc::mojom::browser_controls_params::BrowserControlsParams;
use components_viz_s2::local_surface_id::LocalSurfaceId;
use third_party_blink_s1::manifest_types::DisplayMode;
use ui_base_s1::screen_infos::ScreenInfos;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `blink::mojom::ApplicationContext` (`third_party/blink/public/mojom/manifest/application_context.mojom`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ApplicationContext {
    #[default]
    None = 0,
    Application = 1,
}

/// `ui::mojom::WindowShowState` (`ui/base/mojom/window_show_state.mojom`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WindowShowState {
    #[default]
    Default = 0,
    Normal = 1,
    Minimized = 2,
    Maximized = 3,
    /// Views only, not persisted.
    Inactive = 4,
    Fullscreen = 5,
}

/// `blink::VisualProperties`.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualProperties {
    pub screen_infos: ScreenInfos,
    pub auto_resize_enabled: bool,
    pub min_size_for_auto_resize: Size,
    pub max_size_for_auto_resize: Size,
    pub new_size_device_px: Size,
    pub visible_viewport_size_device_px: Size,
    pub compositor_viewport_pixel_rect: Rect,
    pub browser_controls_params: BrowserControlsParams,
    pub virtual_keyboard_resize_height_device_px: i32,
    pub scroll_focused_node_into_view: bool,
    pub local_surface_id: Option<LocalSurfaceId>,
    pub is_fullscreen_granted: bool,
    pub fullscreen_grant_count: u64,
    pub resizable: bool,
    pub always_on_top_popup: bool,
    pub display_mode: DisplayMode,
    pub application_context: ApplicationContext,
    pub window_show_state: WindowShowState,
    pub zoom_level: f64,
    pub css_zoom_factor: f64,
    pub page_scale_factor: f32,
    pub compositing_scale_factor: f32,
    pub cursor_accessibility_scale_factor: f32,
    pub root_widget_viewport_segments: Vec<Rect>,
    pub is_pinch_gesture_active: bool,
    pub window_controls_overlay_rect: Rect,
}

impl Default for VisualProperties {
    /// `VisualProperties::VisualProperties()`: the initializers of the fields.
    fn default() -> Self {
        Self {
            screen_infos: ScreenInfos::default(),
            auto_resize_enabled: false,
            min_size_for_auto_resize: Size::default(),
            max_size_for_auto_resize: Size::default(),
            new_size_device_px: Size::default(),
            visible_viewport_size_device_px: Size::default(),
            compositor_viewport_pixel_rect: Rect::default(),
            browser_controls_params: BrowserControlsParams::default(),
            virtual_keyboard_resize_height_device_px: 0,
            scroll_focused_node_into_view: false,
            local_surface_id: None,
            is_fullscreen_granted: false,
            fullscreen_grant_count: 0,
            resizable: true,
            always_on_top_popup: false,
            display_mode: DisplayMode::Undefined,
            application_context: ApplicationContext::None,
            window_show_state: WindowShowState::Default,
            zoom_level: 0.0,
            css_zoom_factor: 1.0,
            page_scale_factor: 1.0,
            compositing_scale_factor: 1.0,
            cursor_accessibility_scale_factor: 1.0,
            root_widget_viewport_segments: Vec::new(),
            is_pinch_gesture_active: false,
            window_controls_overlay_rect: Rect::default(),
        }
    }
}
