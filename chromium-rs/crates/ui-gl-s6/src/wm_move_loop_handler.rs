// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/wm/wm_move_loop_handler.h` and `.cc`: the handler of the
//! move loop that a window manager runs for a drag.
//!
//! The C++ `SetWmMoveLoopHandler` and `GetWmMoveLoopHandler` store the handler
//! as a property of the window. Here they keep a non-owning handle, as
//! `ui_gfx_s9::wm_move_resize_handler` does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_base_s1::class_property::OwnedClassProperty;
use ui_gfx_s1::geometry::vector2d::Vector2d;
use ui_gfx_s9::platform_window_properties::PlatformWindowProperties;

/// `ui::WmMoveLoopHandler`.
pub trait WmMoveLoopHandler {
    /// Starts a move loop for tab drag controller. Returns true on success or
    /// false on fail/cancel.
    fn run_move_loop(&mut self, drag_offset: &Vector2d) -> bool;

    /// Ends the move loop.
    fn end_move_loop(&mut self);
}

/// The key of the `WmMoveLoopHandler*` property of a platform window
/// (`kWmMoveLoopHandlerKey`).
static WM_MOVE_LOOP_HANDLER_KEY: OwnedClassProperty<Weak<RefCell<dyn WmMoveLoopHandler>>> =
    OwnedClassProperty::new("WmMoveLoopHandler");

/// `SetWmMoveLoopHandler(platform_window, drag_handler)`. The window keeps a
/// non-owning handle. `None` removes it.
pub fn set_wm_move_loop_handler(
    platform_window: &mut impl PlatformWindowProperties,
    drag_handler: Option<&Rc<RefCell<dyn WmMoveLoopHandler>>>,
) {
    let value = drag_handler.map(|handler| Box::new(Rc::downgrade(handler)));
    platform_window
        .properties_mut()
        .set_owned_property(&WM_MOVE_LOOP_HANDLER_KEY, value);
}

/// `GetWmMoveLoopHandler(platform_window)`. `None` if none is set, or if the
/// handler has been dropped.
pub fn get_wm_move_loop_handler(
    platform_window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn WmMoveLoopHandler>>> {
    platform_window
        .properties()
        .get_owned_property(&WM_MOVE_LOOP_HANDLER_KEY)
        .and_then(Weak::upgrade)
}

#[cfg(test)]
mod tests;
