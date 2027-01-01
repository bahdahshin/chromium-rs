// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/host/wayland_window_observer.h` and `.cc`: the
//! observer of Wayland windows and their subsurfaces.
//!
//! `WaylandWindow` and `WaylandSubsurface` are in the Wayland host code, which
//! is not in any crate, so they are associated types. The C++
//! `base::CheckedObserver` base class is not needed: observers are held in an
//! observer list of the host.

/// `WaylandWindowObserver`. Every method has an empty default body, as in C++.
pub trait WaylandWindowObserver {
    /// `WaylandWindow`.
    type Window: ?Sized;

    /// `WaylandSubsurface`.
    type Subsurface: ?Sized;

    /// Called when `window` has been added.
    fn on_window_added(&mut self, _window: &Self::Window) {}

    /// Called when `window` has been removed.
    fn on_window_removed(&mut self, _window: &Self::Window) {}

    /// Called when `window` has been ack configured.
    fn on_window_configured(&mut self, _window: &Self::Window) {}

    /// Called when `window` has been assigned a role.
    fn on_window_role_assigned(&mut self, _window: &Self::Window) {}

    /// Called when `window` adds `subsurface`.
    fn on_subsurface_added(&mut self, _window: &Self::Window, _subsurface: &Self::Subsurface) {}

    /// Called when `window` removes `subsurface`.
    fn on_subsurface_removed(&mut self, _window: &Self::Window, _subsurface: &Self::Subsurface) {}

    /// Called when a window is permanently removed from the session it
    /// belonged to.
    fn on_window_removed_from_session(&mut self, _window: &Self::Window) {}
}
