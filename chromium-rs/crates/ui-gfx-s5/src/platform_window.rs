// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `ui/platform_window/platform_window.h` and `.cc`.
//!
//! `PlatformWindow` is an interface, so it is a trait. The C++ class derives
//! from `PropertyHandler`, which is a base class. A Rust trait cannot derive
//! from a struct, so an implementation holds a `PropertyHandler` itself.
//!
//! The pure virtual methods have no default. The C++ methods with a default
//! body have a default here, with the same body.
//!
//! The types that are not ported yet are associated types, and the owner
//! chooses them: `ui::PlatformCursor` is `PlatformCursor`, and `gfx::Transform`
//! is `Transform`. `gfx::Transform` is in `ui-gfx-s4`, which depends on this
//! crate, so it cannot be used here.

use std::sync::Arc;

use ui_base_s1::ui_base_types::ZOrderLevel;
use ui_gfx_s1::geometry::{Point, SizeF};
use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s1::native_ui_types::AcceleratedWidget;
use ui_gfx_s2::geometry::Rect;

use crate::platform_window_delegate::PlatformWindowState;

/// `ui::PlatformWindow`: a window of the host platform.
pub trait PlatformWindow {
    /// `ui::PlatformCursor`, which is not ported yet. The owner chooses the type.
    type PlatformCursor: ?Sized;

    /// `gfx::Transform`, which is not ported yet. The owner chooses the type.
    type Transform: ?Sized;

    /// `SetCursor`: sets the cursor of the window. `None` is a null cursor.
    fn set_cursor(&mut self, cursor: Option<Arc<Self::PlatformCursor>>);

    /// `SetShape`: sets the shape of the window. `native_shape` holds the
    /// rectangles of the shape, and `None` when there is no shape. It does
    /// nothing by default.
    fn set_shape(&mut self, _native_shape: Option<Vec<Rect>>, _transform: &Self::Transform) {}

    /// `Show`. With `inactive`, the window manager must not activate the window.
    /// Most platforms may ignore it.
    fn show(&mut self, inactive: bool);

    /// `Hide`.
    fn hide(&mut self);

    /// `Close`.
    fn close(&mut self);

    /// `IsVisible`.
    fn is_visible(&self) -> bool;

    /// `PrepareForShutdown`: the window will be destroyed soon. It is not always
    /// called before destruction.
    fn prepare_for_shutdown(&mut self);

    /// `SetBoundsInPixels`: sets the bounds, in physical pixels.
    fn set_bounds_in_pixels(&mut self, bounds: Rect);

    /// `GetBoundsInPixels`.
    fn get_bounds_in_pixels(&self) -> Rect;

    /// `SetBoundsInDIP`: sets the bounds, in device-independent pixels.
    fn set_bounds_in_dip(&mut self, bounds: Rect);

    /// `GetBoundsInDIP`.
    fn get_bounds_in_dip(&self) -> Rect;

    /// `SetTitle`, as UTF-16 text.
    fn set_title(&mut self, title: &[u16]);

    /// `SetCapture`.
    fn set_capture(&mut self);

    /// `ReleaseCapture`.
    fn release_capture(&mut self);

    /// `HasCapture`.
    fn has_capture(&self) -> bool;

    /// `SetVideoCapture`. Sets the video capture state of the window.
    fn set_video_capture(&mut self) {}

    /// `ReleaseVideoCapture`. It is not called if the window is deleted while
    /// video capture is active.
    fn release_video_capture(&mut self) {}

    /// `SetFullscreen`. Enters fullscreen when `fullscreen` is true, and exits it
    /// otherwise. `target_display_id` is the display for fullscreen, or the
    /// invalid display id when none is given.
    fn set_fullscreen(&mut self, fullscreen: bool, target_display_id: i64);

    /// `Maximize`.
    fn maximize(&mut self);

    /// `Minimize`.
    fn minimize(&mut self);

    /// `Restore`.
    fn restore(&mut self);

    /// `ShowWindowControlsMenu`, at `point`.
    fn show_window_controls_menu(&mut self, _point: Point) {}

    /// `GetPlatformWindowState`.
    fn get_platform_window_state(&self) -> PlatformWindowState;

    /// `Activate`.
    fn activate(&mut self);

    /// `Deactivate`.
    fn deactivate(&mut self);

    /// `SetUseNativeFrame`: whether the window has the title bar of the windowing
    /// system.
    fn set_use_native_frame(&mut self, use_native_frame: bool);

    /// `ShouldUseNativeFrame`.
    fn should_use_native_frame(&self) -> bool;

    /// `MoveCursorTo`: moves the cursor to `location`, in window coordinates.
    fn move_cursor_to(&mut self, location: Point);

    /// `ConfineCursorToBounds`: confines the cursor to `bounds`, in window
    /// coordinates.
    fn confine_cursor_to_bounds(&mut self, bounds: Rect);

    /// `SetRestoredBoundsInDIP`.
    fn set_restored_bounds_in_dip(&mut self, bounds: Rect);

    /// `GetRestoredBoundsInDIP`.
    fn get_restored_bounds_in_dip(&self) -> Rect;

    /// `SetWindowIcons`: the 16x16 icon for the title bar, and the larger icon
    /// for the app switcher of the host.
    fn set_window_icons(&mut self, window_icon: &ImageSkia, app_icon: &ImageSkia);

    /// `SizeConstraintsChanged`: the size constraints of the host changed.
    fn size_constraints_changed(&mut self);

    /// `ShouldWindowContentsBeTransparent`: false by default.
    fn should_window_contents_be_transparent(&self) -> bool {
        false
    }

    /// `SetZOrderLevel`. Platforms that do not order windows keep the default.
    fn set_z_order_level(&mut self, _order: ZOrderLevel) {}

    /// `GetZOrderLevel`. Always normal by default.
    fn get_z_order_level(&self) -> ZOrderLevel {
        ZOrderLevel::Normal
    }

    /// `StackAbove`: stacks the window on top of `widget`.
    fn stack_above(&mut self, _widget: AcceleratedWidget) {}

    /// `StackAtTop`.
    fn stack_at_top(&mut self) {}

    /// `FlashFrame`: draws attention to the window when `flash_frame` is set, and
    /// stops doing so when it is not.
    fn flash_frame(&mut self, _flash_frame: bool) {}

    /// `SetAspectRatio`: the aspect ratio kept during interactive resizing. It
    /// excludes the title bar and the borders.
    fn set_aspect_ratio(&mut self, _aspect_ratio: SizeF) {}

    /// `IsAnimatingClosed`: whether the window was closed but is still shown by
    /// animations.
    fn is_animating_closed(&self) -> bool {
        false
    }

    /// `SetOpacity`.
    fn set_opacity(&mut self, _opacity: f32) {}

    /// `SetVisibilityChangedAnimationsEnabled`.
    fn set_visibility_changed_animations_enabled(&mut self, _enabled: bool) {}

    /// `SetWindowClass`: the identity that the window manager uses for the
    /// application.
    fn set_window_class(
        &mut self,
        _wm_class_name: &str,
        _wm_class_class: &str,
        _wayland_app_id: &str,
    ) {
    }

    /// `GetWindowUniqueId`. Empty by default.
    fn get_window_unique_id(&self) -> String {
        String::new()
    }

    /// `ShouldUpdateWindowShape`: whether the host should update the window
    /// shape, rather than the platform window or the frame views.
    fn should_update_window_shape(&self) -> bool {
        false
    }

    /// `CanSetDecorationInsets`: whether the window manager can set the frame
    /// extents for client-side decorations.
    fn can_set_decoration_insets(&self) -> bool {
        false
    }

    /// `OnDecorationInsetsChanged`: the client-side decoration insets changed, and
    /// the bounds are adjusted so that the area inside them keeps its size.
    fn on_decoration_insets_changed(&mut self) {}

    /// `SetOpaqueRegion`: the region of the window that is opaque, in pixels.
    /// `None` or an empty region resets it.
    fn set_opaque_region(&mut self, _region_px: Option<Vec<Rect>>) {}

    /// `SetInputRegion`: the clickable region of the window, in pixels. `None`
    /// resets it.
    fn set_input_region(&mut self, _region_px: Option<Vec<Rect>>) {}

    /// `IsClientControlledWindowMovementSupported`: true by default.
    fn is_client_controlled_window_movement_supported(&self) -> bool {
        true
    }

    /// `GetCompositorEnforcedNativeFrame`: whether the compositor enforces
    /// server-side (true) or client-side (false) decorations, or `None` when it
    /// honors `set_use_native_frame`.
    fn get_compositor_enforced_native_frame(&self) -> Option<bool> {
        None
    }

    /// `NotifyStartupComplete`: tells the desktop that the application finished
    /// loading.
    fn notify_startup_complete(&mut self, _startup_id: &str) {}

    /// `SetGtkApplicationDBusProperties`: the D-Bus connection and object path
    /// that export the application's `org.gtk.Actions`. Empty strings clear them.
    fn set_gtk_application_dbus_properties(
        &mut self,
        _unique_bus_name: &str,
        _application_object_path: &str,
    ) {
    }
}
