// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/wm/wm_move_resize_handler.h` and `.cc`: the interface
//! that starts a window move or resize from the window manager.
//!
//! The free functions `SetWmMoveResizeHandler` and `GetWmMoveResizeHandler` store
//! the handler as a property of the window: [`set_wm_move_resize_handler`] and
//! [`get_wm_move_resize_handler`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use ui_gfx_s1::geometry::point::Point;

use ui_base_s1::class_property::OwnedClassProperty;

use crate::platform_window_properties::PlatformWindowProperties;

/// `ui::WmMoveResizeHandler`.
pub trait WmMoveResizeHandler {
    /// `DispatchHostWindowDragMovement(hittest, pointer_location_in_px)`.
    fn dispatch_host_window_drag_movement(&mut self, hittest: i32, pointer_location_in_px: &Point);
}

/// The key of the `WmMoveResizeHandler` property of a window.
static WM_MOVE_RESIZE_HANDLER_KEY: OwnedClassProperty<Weak<RefCell<dyn WmMoveResizeHandler>>> =
    OwnedClassProperty::new("WmMoveResizeHandler");

/// `SetWmMoveResizeHandler(platform_window, handler)`. The window keeps a
/// non-owning handle. `None` removes it.
pub fn set_wm_move_resize_handler(
    platform_window: &mut impl PlatformWindowProperties,
    handler: Option<&Rc<RefCell<dyn WmMoveResizeHandler>>>,
) {
    let value = handler.map(|handler| Box::new(Rc::downgrade(handler)));
    platform_window
        .properties_mut()
        .set_owned_property(&WM_MOVE_RESIZE_HANDLER_KEY, value);
}

/// `GetWmMoveResizeHandler(platform_window)`. `None` if none is set, or if the
/// handler has been dropped.
pub fn get_wm_move_resize_handler(
    platform_window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn WmMoveResizeHandler>>> {
    platform_window
        .properties()
        .get_owned_property(&WM_MOVE_RESIZE_HANDLER_KEY)
        .and_then(Weak::upgrade)
}
