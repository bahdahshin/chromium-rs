// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/extensions/x11_extension.h` and `.cc`: the interface of
//! the X11 extension of a platform window.
//!
//! The C++ `SetX11Extension` and `GetX11Extension` store the extension as a
//! property of the window. Here they are [`set_x11_extension`] and
//! [`get_x11_extension`], which keep a non-owning handle, as
//! `ui_gfx_s9::wm_move_resize_handler` does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_base_s1::class_property::OwnedClassProperty;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s9::platform_window_properties::PlatformWindowProperties;

/// `ui::X11ExtensionDelegate`. Its methods are not in this crate: this
/// interface only passes the delegate on.
pub trait X11ExtensionDelegate {}

/// `ui::X11Extension`.
pub trait X11Extension {
    /// Returns whether an XSync extension is available at the current platform.
    fn is_sync_extension_available(&self) -> bool;

    /// Returns a best-effort guess as to whether the WM is tiling (true) or
    /// stacking (false).
    fn is_wm_tiling(&self) -> bool;

    /// Handles CompleteSwapAfterResize event coming from the compositor
    /// observer.
    fn on_complete_swap_after_resize(&mut self, new_size: &Size);

    /// Returns the current bounds in terms of the X11 Root Window including the
    /// borders provided by the window manager (if any).
    fn get_x_root_window_outer_bounds(&self) -> Rect;

    /// Asks X11 to lower the Xwindow down the stack so that it does not obscure
    /// any sibling windows.
    fn lower_x_window(&mut self);

    /// Forces this window to be unmanaged by the window manager if
    /// `override_redirect` is true.
    fn set_override_redirect(&mut self, override_redirect: bool);

    /// Returns true if `set_override_redirect` would be compatible with the WM.
    fn can_reset_override_redirect(&self) -> bool;

    /// Sets the delegate. The extension keeps a non-owning handle, and `None`
    /// clears it.
    fn set_x11_extension_delegate(&mut self, delegate: Option<Weak<dyn X11ExtensionDelegate>>);

    /// Indicates whether a WmSync is pending. Should only be used for testing.
    fn is_wm_sync_active_for_test(&mut self) -> bool;

    /// Called after the frame type (system title bar vs. custom frame) changed
    /// and the new frame view was created. Updates the client-side decoration
    /// insets and adjusts the window bounds so that the area inside the
    /// decorations keeps its position and size.
    fn on_frame_type_changed(&mut self);
}

/// The key of the `X11Extension*` property of a platform window
/// (`kX11ExtensionKey`).
static X11_EXTENSION_KEY: OwnedClassProperty<Weak<RefCell<dyn X11Extension>>> =
    OwnedClassProperty::new("X11Extension");

/// `X11Extension::SetX11Extension(platform_window, x11_extension)`. The window
/// keeps a non-owning handle. `None` removes it.
pub fn set_x11_extension(
    platform_window: &mut impl PlatformWindowProperties,
    x11_extension: Option<&Rc<RefCell<dyn X11Extension>>>,
) {
    let value = x11_extension.map(|extension| Box::new(Rc::downgrade(extension)));
    platform_window
        .properties_mut()
        .set_owned_property(&X11_EXTENSION_KEY, value);
}

/// `GetX11Extension(platform_window)`. `None` if none is set, or if the
/// extension has been dropped.
pub fn get_x11_extension(
    platform_window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn X11Extension>>> {
    platform_window
        .properties()
        .get_owned_property(&X11_EXTENSION_KEY)
        .and_then(Weak::upgrade)
}

#[cfg(test)]
mod tests;
