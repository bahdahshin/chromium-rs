// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/extensions/wayland_extension.h` and `.cc`: the Wayland
//! interfaces of a platform window.
//!
//! Both classes are pure virtual apart from their destructors, so they are
//! traits. The free functions that store them as window properties are not
//! ported here (see `PORTED.tsv`). `ui::mojom::DragEventSource` is not in the
//! tree, so [`WaylandToplevelExtension`] takes it as the type parameter `S`.

/// `ui::WaylandExtension`.
use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_base_s1::class_property::OwnedClassProperty;

use crate::platform_window_properties::PlatformWindowProperties;

pub trait WaylandExtension {
    /// `RoundTripQueue()`.
    fn round_trip_queue(&mut self);

    /// `HasInFlightRequestsForState()`.
    fn has_in_flight_requests_for_state(&self) -> bool;

    /// `GetVizSequenceIdForAppliedState()`.
    fn get_viz_sequence_id_for_applied_state(&self) -> i64;

    /// `GetVizSequenceIdForLatchedState()`.
    fn get_viz_sequence_id_for_latched_state(&self) -> i64;

    /// `SetLatchImmediately(latch_immediately)`.
    fn set_latch_immediately(&mut self, latch_immediately: bool);

    /// `ActivateWithinToplevel()`.
    fn activate_within_toplevel(&mut self);
}

/// `ui::WaylandToplevelExtension`, where `S` is `ui::mojom::DragEventSource`.
pub trait WaylandToplevelExtension<S> {
    /// `StartWindowDraggingSessionIfNeeded(event_source, allow_system_drag)`.
    fn start_window_dragging_session_if_needed(&mut self, event_source: S, allow_system_drag: bool);

    /// `SupportsPointerLock()`.
    fn supports_pointer_lock(&mut self) -> bool;

    /// `LockPointer(enabled)`.
    fn lock_pointer(&mut self, enabled: bool);

    /// `SetUseUnadjustedMovement(enabled)`.
    fn set_use_unadjusted_movement(&mut self, enabled: bool);

    /// `SetAppmenu(service_name, object_path)`.
    fn set_appmenu(&mut self, service_name: &str, object_path: &str);

    /// `UnsetAppmenu()`.
    fn unset_appmenu(&mut self);
}

/// The key of the `WaylandExtension` property of a window.
static WAYLAND_EXTENSION_KEY: OwnedClassProperty<Weak<RefCell<dyn WaylandExtension>>> =
    OwnedClassProperty::new("WaylandExtension");

/// The key of the `WaylandToplevelExtension` property. The value is a boxed
/// `Weak<RefCell<dyn WaylandToplevelExtension<S>>>`, because the key cannot
/// depend on `S`.
static WAYLAND_TOPLEVEL_EXTENSION_KEY: OwnedClassProperty<Box<dyn Any>> =
    OwnedClassProperty::new("WaylandToplevelExtension");

/// `WaylandExtension::SetWaylandExtension(window, extension)`. The window keeps
/// a non-owning handle. `None` removes it.
pub fn set_wayland_extension(
    window: &mut impl PlatformWindowProperties,
    extension: Option<&Rc<RefCell<dyn WaylandExtension>>>,
) {
    let value = extension.map(|extension| Box::new(Rc::downgrade(extension)));
    window
        .properties_mut()
        .set_owned_property(&WAYLAND_EXTENSION_KEY, value);
}

/// `GetWaylandExtension(window)`. `None` if none is set, or if the extension
/// has been dropped.
pub fn get_wayland_extension(
    window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn WaylandExtension>>> {
    window
        .properties()
        .get_owned_property(&WAYLAND_EXTENSION_KEY)
        .and_then(Weak::upgrade)
}

/// `WaylandToplevelExtension::SetWaylandToplevelExtension(window, extension)`.
/// The window keeps a non-owning handle. `None` removes it.
pub fn set_wayland_toplevel_extension<S: 'static>(
    window: &mut impl PlatformWindowProperties,
    extension: Option<&Rc<RefCell<dyn WaylandToplevelExtension<S>>>>,
) {
    let value =
        extension.map(|extension| Box::new(Box::new(Rc::downgrade(extension)) as Box<dyn Any>));
    window
        .properties_mut()
        .set_owned_property(&WAYLAND_TOPLEVEL_EXTENSION_KEY, value);
}

/// `GetWaylandToplevelExtension(window)`. `None` if none is set, or if the
/// extension has been dropped.
pub fn get_wayland_toplevel_extension<S: 'static>(
    window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn WaylandToplevelExtension<S>>>> {
    let stored = window
        .properties()
        .get_owned_property(&WAYLAND_TOPLEVEL_EXTENSION_KEY)?;
    (**stored)
        .downcast_ref::<Weak<RefCell<dyn WaylandToplevelExtension<S>>>>()?
        .upgrade()
}
