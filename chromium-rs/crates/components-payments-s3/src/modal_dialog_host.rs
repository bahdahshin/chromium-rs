// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_modal/modal_dialog_host.h` and `modal_dialog_host.cc`.
//!
//! Both classes are interfaces in C++. The view of the host is an associated
//! type, since `gfx::NativeView` is a platform handle.

use std::rc::Rc;

use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::size::Size;

/// `web_modal::ModalDialogHostObserver`.
pub trait ModalDialogHostObserver {
    /// The position of the dialog must be computed again.
    fn on_position_requires_update(&self);
    /// The host is being destroyed.
    fn on_host_destroying(&self);
}

/// `web_modal::ModalDialogHost`: the window that a modal dialog is shown on.
pub trait ModalDialogHost {
    /// `gfx::NativeView` of the host.
    type NativeView;

    /// `GetHostView()`.
    fn get_host_view(&self) -> Self::NativeView;

    /// `GetDialogPosition(const gfx::Size& size)`: where the dialog goes.
    fn get_dialog_position(&mut self, size: &Size) -> Point;

    /// `ShouldActivateDialog()`: true unless the host overrides it.
    fn should_activate_dialog(&self) -> bool {
        true
    }

    /// `ShouldConstrainDialogBoundsByHost()`: true unless the host overrides it.
    fn should_constrain_dialog_bounds_by_host(&mut self) -> bool {
        true
    }

    /// `AddObserver(ModalDialogHostObserver*)`.
    fn add_observer(&mut self, observer: &Rc<dyn ModalDialogHostObserver>);

    /// `RemoveObserver(ModalDialogHostObserver*)`.
    fn remove_observer(&mut self, observer: &Rc<dyn ModalDialogHostObserver>);

    /// `NotifyPositionRequiresUpdate()`: does nothing unless the host overrides
    /// it.
    fn notify_position_requires_update(&mut self) {}
}
