// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `ui/platform_window/platform_window_delegate.h` and `.cc`.
//!
//! `PlatformWindowDelegate` is an interface, so it is a trait. The C++ class
//! has default implementations for most methods, and they are the default
//! methods here. Methods that are pure virtual in C++ have no default.
//!
//! The types that this interface uses but that are not ported yet are
//! parameters of the trait: `ui::Event` is the associated type `Event`, and
//! `SkPath` is the associated type `Path`. `OwnedWindowAnchor` is ported in
//! `owned_window_anchor`.

use std::sync::Arc;

use crate::owned_window_anchor::OwnedWindowAnchor;
use ui_base_s1::ui_base_types::{WindowManagerCapabilities, WindowTiledEdges};
use ui_gfx_s1::geometry::{Insets, Point, PointF, Size};
use ui_gfx_s1::native_ui_types::AcceleratedWidget;
use ui_gfx_s2::geometry::Rect;
use ui_gfx_s3::display_color_spaces::DisplayColorSpacesRef;

/// `ui::PlatformWindowState`: the state of a platform window. The values are
/// the C++ ones, since `ToString` prints them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PlatformWindowState {
    #[default]
    Unknown = 0,
    Maximized = 1,
    Minimized = 2,
    Normal = 3,
    FullScreen = 4,
}

/// `ui::PlatformWindowOcclusionState`: whether the window is occluded. The
/// values are the C++ ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PlatformWindowOcclusionState {
    #[default]
    Unknown = 0,
    Visible = 1,
    Occluded = 2,
    Hidden = 3,
}

/// `PlatformWindowDelegate::RotateDirection`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RotateDirection {
    Forward,
    Backward,
}

/// `PlatformWindowDelegate::BoundsChange`: what changed in the bounds of a
/// window. The Fuchsia field `system_ui_overlap` is not ported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoundsChange {
    /// True if the bounds change moved the origin.
    pub origin_changed: bool,
}

impl BoundsChange {
    /// A change of the bounds, which moved the origin if `origin_changed`.
    pub const fn new(origin_changed: bool) -> Self {
        Self { origin_changed }
    }
}

/// `PlatformWindowDelegate::State`: the data of a window that is synchronized
/// with the compositor, and that is acknowledged with a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// The current state of the platform window.
    pub window_state: PlatformWindowState,
    /// The tiled edges of the window.
    pub tiled_edges: WindowTiledEdges,
    /// The capabilities that the window manager supports for this window.
    pub wm_capabilities: WindowManagerCapabilities,
    /// The bounds in DIP. Only the size of `bounds_dip` decides whether a new
    /// frame is produced.
    pub bounds_dip: Rect,
    /// The size of the window geometry, excluding the client-side decoration
    /// insets, in Wayland DIP. It is not scaled by `ui_scale`.
    pub geometry_size_dip: Size,
    /// The size in pixels.
    pub size_px: Size,
    /// The scale factor of the output where the window is.
    pub window_scale: f32,
    /// The scale of the window UI content. See the C++ comments for the
    /// difference with `window_scale`.
    pub ui_scale: f32,
    /// The occlusion state.
    pub occlusion_state: PlatformWindowOcclusionState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            window_state: PlatformWindowState::Unknown,
            tiled_edges: WindowTiledEdges::default(),
            wm_capabilities: WindowManagerCapabilities::default(),
            bounds_dip: Rect::default(),
            geometry_size_dip: Size::default(),
            size_px: Size::default(),
            window_scale: 1.0,
            ui_scale: 1.0,
            occlusion_state: PlatformWindowOcclusionState::Unknown,
        }
    }
}

impl State {
    /// `WillProduceFrameOnUpdateFrom`: whether updating from `old` to this state
    /// produces a frame.
    ///
    /// None of these changes produces a frame: the bounds origin, the window
    /// geometry size, the UI scale, and the occlusion state, which depends on
    /// information that is not here. A change of the window state, of the bounds
    /// size, of the pixel size or of the window scale does.
    pub fn will_produce_frame_on_update_from(&self, old: &State) -> bool {
        // A change of the window manager capabilities produces a frame, since the
        // delegate relayouts even without a bounds change.
        if old.wm_capabilities != self.wm_capabilities {
            return true;
        }
        old.window_state != self.window_state
            || old.bounds_dip.size() != self.bounds_dip.size()
            || old.size_px != self.size_px
            || old.window_scale != self.window_scale
    }

    /// `ToString`: the state as text, with the C++ field names. The floats are
    /// printed with Rust's shortest form, not with the C++ default of six
    /// significant digits.
    pub fn to_string_for_debug(&self) -> String {
        let tiled = self.tiled_edges;
        let caps = self.wm_capabilities;
        format!(
            "State {{window_state = {}, tiled_edges = {{left = {}, right = {}, top = {}, bottom = {}}}, \
             wm_capabilities = {{window_menu = {}, maximize = {}, fullscreen = {}, minimize = {}}}, \
             bounds_dip = {}, geometry_size_dip = {}, size_px = {}, window_scale = {}, ui_scale = {}, \
             occlusion_state = {}}}",
            self.window_state as i32,
            i32::from(tiled.left),
            i32::from(tiled.right),
            i32::from(tiled.top),
            i32::from(tiled.bottom),
            i32::from(caps.window_menu),
            i32::from(caps.maximize),
            i32::from(caps.fullscreen),
            i32::from(caps.minimize),
            self.bounds_dip,
            self.geometry_size_dip,
            self.size_px,
            self.window_scale,
            self.ui_scale,
            self.occlusion_state as i32,
        )
    }
}

/// `ui::PlatformWindowDelegate`: the callbacks that a platform window makes to
/// its owner.
pub trait PlatformWindowDelegate {
    /// `ui::Event`, which is not ported yet. The owner chooses the type.
    type Event: ?Sized;

    /// `SkPath`, which is not ported yet. The owner chooses the type. The
    /// default is the empty path.
    type Path: Default;

    /// `GetWindowMaskForWindowShapeInPixels`: the mask of the window shape, in
    /// pixels. The empty path by default.
    fn get_window_mask_for_window_shape_in_pixels(&mut self) -> Self::Path {
        Self::Path::default()
    }

    /// `GetOwnedWindowAnchorAndRectInDIP`: the anchor of an owned window. `None`
    /// by default.
    fn get_owned_window_anchor_and_rect_in_dip(&mut self) -> Option<OwnedWindowAnchor> {
        None
    }

    /// `CalculateInsetsInDIP`: the client-side decoration insets for the state.
    fn calculate_insets_in_dip(&self, _window_state: PlatformWindowState) -> Insets {
        Insets::default()
    }

    /// `OnBoundsChanged`.
    fn on_bounds_changed(&mut self, change: BoundsChange);

    /// `OnDamageRect`: `damaged_region` is in the platform window's coordinates,
    /// in physical pixels.
    fn on_damage_rect(&mut self, damaged_region: Rect);

    /// `DispatchEvent`.
    fn dispatch_event(&mut self, event: &mut Self::Event);

    /// `OnCloseRequest`.
    fn on_close_request(&mut self);

    /// `OnClosed`.
    fn on_closed(&mut self);

    /// `OnWindowStateChanged`.
    fn on_window_state_changed(
        &mut self,
        old_state: PlatformWindowState,
        new_state: PlatformWindowState,
    );

    /// `OnWindowTiledStateChanged` (Linux).
    fn on_window_tiled_state_changed(&mut self, _new_tiled_edges: WindowTiledEdges) {}

    /// `OnCompositorEnforcedNativeFrameChanged` (Linux).
    fn on_compositor_enforced_native_frame_changed(&mut self) {}

    /// `OnWindowManagerCapabilitiesChanged` (Linux).
    fn on_window_manager_capabilities_changed(
        &mut self,
        _new_capabilities: WindowManagerCapabilities,
    ) {
    }

    /// `OnRotateFocus`: rotates the focus within the window. Returns true if
    /// there are more views after the rotation. `reset` restarts the focus at
    /// the first view for `direction`.
    fn on_rotate_focus(&mut self, _direction: RotateDirection, _reset: bool) -> bool {
        false
    }

    /// `OnLostCapture`.
    fn on_lost_capture(&mut self);

    /// `OnAcceleratedWidgetAvailable`.
    fn on_accelerated_widget_available(&mut self, widget: AcceleratedWidget);

    /// `OnWillDestroyAcceleratedWidget`.
    fn on_will_destroy_accelerated_widget(&mut self);

    /// `OnAcceleratedWidgetDestroyed`. Not called while the platform window is
    /// being destroyed.
    fn on_accelerated_widget_destroyed(&mut self);

    /// `OnActivationChanged`.
    fn on_activation_changed(&mut self, active: bool);

    /// `OnPaintAsActiveChanged`: the compositor's paint-as-active hint changed.
    fn on_paint_as_active_changed(&mut self, _paint_as_active: bool) {}

    /// `GetMinimumSizeForWindow`, in DIP.
    fn get_minimum_size_for_window(&self) -> Option<Size> {
        None
    }

    /// `GetMaximumSizeForWindow`, in DIP.
    fn get_maximum_size_for_window(&self) -> Option<Size> {
        None
    }

    /// `CanMaximize`.
    fn can_maximize(&self) -> bool {
        false
    }

    /// `CanFullscreen`.
    fn can_fullscreen(&self) -> bool {
        false
    }

    /// `OnCursorUpdate`: the cursor may need to change, as when it enters the
    /// window.
    fn on_cursor_update(&mut self);

    /// `OnOcclusionStateChanged`.
    fn on_occlusion_state_changed(&mut self, _occlusion_state: PlatformWindowOcclusionState) {}

    /// `OnStateUpdate`: updates the state that the compositor synchronizes. Returns
    /// the sequence id of the frame that acknowledges the update, or -1 if the
    /// update does not need a frame. The C++ default is NOTREACHED, so there is no
    /// default here.
    fn on_state_update(&mut self, old: &State, latest: &State) -> i64;

    /// `OnDisplayColorSpacesChanged`. The C++ default only logs once with
    /// `NOTIMPLEMENTED_LOG_ONCE`, which is not reproduced here.
    fn on_display_color_spaces_changed(&mut self, _color_spaces: Arc<DisplayColorSpacesRef>) {}

    /// `ConvertRectToPixels`: converts `rect_in_dip` to pixels.
    fn convert_rect_to_pixels(&self, rect_in_dip: Rect) -> Rect {
        rect_in_dip
    }

    /// `ConvertRectToDIP`: converts `rect_in_pixels` to DIP.
    fn convert_rect_to_dip(&self, rect_in_pixels: Rect) -> Rect {
        rect_in_pixels
    }

    /// `ConvertPointToPixels`: converts `point_in_dip` to pixels.
    fn convert_point_to_pixels(&self, point_in_dip: Point) -> Point {
        point_in_dip
    }

    /// `ConvertScreenPointToLocalDIP`: converts a screen point in pixels to DIP,
    /// in the window's local coordinates.
    fn convert_screen_point_to_local_dip(&self, screen_in_pixels: Point) -> PointF {
        PointF::from(screen_in_pixels)
    }

    /// `ConvertInsetsToPixels`: converts `insets_dip` to pixels.
    fn convert_insets_to_pixels(&self, insets_dip: Insets) -> Insets {
        insets_dip
    }
}
