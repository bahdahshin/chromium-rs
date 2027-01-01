// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/wm/wm_drop_handler.h` and `.cc`: the interface that
//! receives a drag into a window from the window manager.
//!
//! `OSExchangeData` is not in the tree, so the data is the associated type
//! `ExchangeData`. The free functions `SetWmDropHandler` and `GetWmDropHandler`
//! are window properties and are not ported here (see `PORTED.tsv`).

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use ui_gfx_s1::geometry::point_f::PointF;

use ui_base_s1::class_property::OwnedClassProperty;

use crate::platform_window_properties::PlatformWindowProperties;

/// `ui::WmDropHandler`.
pub trait WmDropHandler {
    /// The `OSExchangeData` of the drag.
    type ExchangeData;

    /// `OnDragEnter(point, operations, modifiers)`.
    fn on_drag_enter(&mut self, point: &PointF, operations: i32, modifiers: i32);

    /// `OnDragDataAvailable(data)`.
    fn on_drag_data_available(&mut self, data: Box<Self::ExchangeData>);

    /// `OnDragMotion(point, operations, modifiers)`. Returns the drag operation.
    fn on_drag_motion(&mut self, point: &PointF, operations: i32, modifiers: i32) -> i32;

    /// `OnDragDrop(modifiers)`.
    fn on_drag_drop(&mut self, modifiers: i32);

    /// `OnDragLeave()`.
    fn on_drag_leave(&mut self);
}

/// The key of the `WmDropHandler` property. The value is a boxed
/// `Weak<RefCell<dyn WmDropHandler<ExchangeData = E>>>`, because the key cannot
/// depend on `E`.
static WM_DROP_HANDLER_KEY: OwnedClassProperty<Box<dyn Any>> =
    OwnedClassProperty::new("WmDropHandler");

/// `SetWmDropHandler(platform_window, drop_handler)`. The window keeps a
/// non-owning handle. `None` removes it.
pub fn set_wm_drop_handler<E: 'static>(
    platform_window: &mut impl PlatformWindowProperties,
    drop_handler: Option<&Rc<RefCell<dyn WmDropHandler<ExchangeData = E>>>>,
) {
    let value = drop_handler
        .map(|drop_handler| Box::new(Box::new(Rc::downgrade(drop_handler)) as Box<dyn Any>));
    platform_window
        .properties_mut()
        .set_owned_property(&WM_DROP_HANDLER_KEY, value);
}

/// `GetWmDropHandler(platform_window)`. `None` if none is set, or if the handler
/// has been dropped.
pub fn get_wm_drop_handler<E: 'static>(
    platform_window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn WmDropHandler<ExchangeData = E>>>> {
    let stored = platform_window
        .properties()
        .get_owned_property(&WM_DROP_HANDLER_KEY)?;
    (**stored)
        .downcast_ref::<Weak<RefCell<dyn WmDropHandler<ExchangeData = E>>>>()?
        .upgrade()
}
