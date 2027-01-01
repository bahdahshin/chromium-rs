// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::PlatformWindowInitProperties`: the properties that a platform window is
//! created with.
//!
//! The Linux, ChromeOS and Ozone fields are kept, since this port targets
//! Linux and ChromeOS. The Fuchsia fields (FIDL tokens, the Scenic delegate)
//! are not ported. The delegate interfaces are in other headers. Only the
//! pointer to each one is kept, as a `Weak` reference that the caller owns.

use std::rc::Weak;

use third_party_api::skia::Color;
use ui_base_s1::ui_base_types::ZOrderLevel;
use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s1::native_ui_types::AcceleratedWidget;
use ui_gfx_s2::geometry::rect::Rect;

/// `ui::PlatformWindowType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlatformWindowType {
    #[default]
    Window,
    Popup,
    Menu,
    Tooltip,
    Drag,
    Bubble,
}

/// `ui::PlatformWindowOpacity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlatformWindowOpacity {
    InferOpacity,
    #[default]
    OpaqueWindow,
    TranslucentWindow,
}

/// `ui::PlatformWindowShadowType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlatformWindowShadowType {
    #[default]
    Default,
    None,
    Drop,
}

/// `ui::WorkspaceExtensionDelegate`: its interface is in another header.
pub trait WorkspaceExtensionDelegate {}

/// `ui::X11ExtensionDelegate`: its interface is in another header.
pub trait X11ExtensionDelegate {}

/// `ui::PlatformWindowInitProperties`.
#[derive(Debug)]
pub struct PlatformWindowInitProperties {
    /// The type of window: a window, a popup, a menu and so on.
    pub type_: PlatformWindowType,
    /// The initial bounds. They can be empty.
    pub bounds: Rect,
    /// The native widget of the parent. It is used to find the parent among the
    /// platform windows.
    pub parent_widget: AcceleratedWidget,
    /// The opacity of the window.
    pub opacity: PlatformWindowOpacity,
    pub accept_events: bool,
    pub activatable: bool,
    pub keep_on_top: bool,
    pub is_security_surface: bool,
    pub visible_on_all_workspaces: bool,
    pub remove_standard_frame: bool,
    pub workspace: String,
    pub z_order: ZOrderLevel,
    pub workspace_extension_delegate: Option<Weak<dyn WorkspaceExtensionDelegate>>,
    pub shadow_type: PlatformWindowShadowType,

    // Linux and ChromeOS.
    pub prefer_dark_theme: bool,
    pub icon: Option<Weak<ImageSkia>>,
    pub background_color: Option<Color>,
    /// The `res_name` and `res_class` of the `WM_CLASS` property.
    pub wm_role_name: String,
    pub wm_class_name: String,
    pub wm_class_class: String,
    pub x11_extension_delegate: Option<Weak<dyn X11ExtensionDelegate>>,
    /// The application ID of Wayland, used to match the desktop entry.
    pub wayland_app_id: String,
    /// The startup ID or XDG activation token, for X11 and Wayland.
    pub startup_id: String,
    /// The id of the display that the window is created on.
    pub display_id: Option<i64>,

    // Ozone.
    pub inhibit_keyboard_shortcuts: bool,
    pub session_id: String,
    pub session_window_new_id: i32,
    pub session_window_restore_id: Option<i32>,

    pub enable_compositing_based_throttling: bool,
    pub compositor_memory_limit_mb: usize,
}

impl Default for PlatformWindowInitProperties {
    /// The default values of the C++ struct.
    fn default() -> Self {
        Self {
            type_: PlatformWindowType::Window,
            bounds: Rect::default(),
            parent_widget: 0,
            opacity: PlatformWindowOpacity::OpaqueWindow,
            accept_events: true,
            activatable: true,
            keep_on_top: false,
            is_security_surface: false,
            visible_on_all_workspaces: false,
            remove_standard_frame: false,
            workspace: String::new(),
            z_order: ZOrderLevel::Normal,
            workspace_extension_delegate: None,
            shadow_type: PlatformWindowShadowType::Default,
            prefer_dark_theme: false,
            icon: None,
            background_color: None,
            wm_role_name: String::new(),
            wm_class_name: String::new(),
            wm_class_class: String::new(),
            x11_extension_delegate: None,
            wayland_app_id: String::new(),
            startup_id: String::new(),
            display_id: None,
            inhibit_keyboard_shortcuts: false,
            session_id: String::new(),
            session_window_new_id: 0,
            session_window_restore_id: None,
            enable_compositing_based_throttling: false,
            compositor_memory_limit_mb: 0,
        }
    }
}

impl PlatformWindowInitProperties {
    /// `PlatformWindowInitProperties(const gfx::Rect& bounds)`: the defaults,
    /// with the given initial bounds.
    pub fn with_bounds(bounds: Rect) -> Self {
        Self {
            bounds,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_struct() {
        let props = PlatformWindowInitProperties::default();
        assert_eq!(props.type_, PlatformWindowType::Window);
        assert_eq!(props.parent_widget, 0);
        assert_eq!(props.opacity, PlatformWindowOpacity::OpaqueWindow);
        assert!(props.accept_events);
        assert!(props.activatable);
        assert!(!props.keep_on_top);
        assert_eq!(props.z_order, ZOrderLevel::Normal);
        assert_eq!(props.shadow_type, PlatformWindowShadowType::Default);
        assert!(props.background_color.is_none());
        assert!(props.display_id.is_none());
        assert!(props.session_window_restore_id.is_none());
        assert_eq!(props.compositor_memory_limit_mb, 0);
    }

    #[test]
    fn with_bounds_keeps_the_defaults() {
        let bounds = Rect::from_xywh(1, 2, 3, 4);
        let props = PlatformWindowInitProperties::with_bounds(bounds);
        assert_eq!(props.bounds, bounds);
        assert!(props.activatable);
    }
}
