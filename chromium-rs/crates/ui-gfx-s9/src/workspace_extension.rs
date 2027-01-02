// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/extensions/workspace_extension.h` and `.cc`: the
//! interfaces that a platform window offers for its virtual desktop.
//!
//! The C++ class is pure virtual apart from the destructor, so it is a trait.
//! The functions `SetWorkspaceExtension` and `GetWorkspaceExtension` store the
//! extension as a property of the window: [`set_workspace_extension`] and
//! [`get_workspace_extension`]. The C++ `SetWorkspaceExtension` is a protected
//! member of the class; here it is a free function that takes the window.

/// `ui::WorkspaceExtensionDelegate`: told when the window moves to another
/// workspace.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_base_s1::class_property::OwnedClassProperty;

use crate::platform_window_properties::PlatformWindowProperties;

pub trait WorkspaceExtensionDelegate {
    /// `OnWorkspaceChanged()`.
    fn on_workspace_changed(&mut self);
}

/// `ui::WorkspaceExtension`.
pub trait WorkspaceExtension {
    /// `GetWorkspace()`: the name of the workspace the window is on.
    fn get_workspace(&self) -> String;

    /// `SetVisibleOnAllWorkspaces(always_visible)`.
    fn set_visible_on_all_workspaces(&mut self, always_visible: bool);

    /// `IsVisibleOnAllWorkspaces()`.
    fn is_visible_on_all_workspaces(&self) -> bool;

    /// `SetWorkspaceExtensionDelegate(delegate)`. The delegate is not owned.
    fn set_workspace_extension_delegate(
        &mut self,
        delegate: Option<&mut dyn WorkspaceExtensionDelegate>,
    );
}

/// The key of the `WorkspaceExtension` property of a window.
static WORKSPACE_EXTENSION_KEY: OwnedClassProperty<Weak<RefCell<dyn WorkspaceExtension>>> =
    OwnedClassProperty::new("WorkspaceExtension");

/// `SetWorkspaceExtension(window, extension)`. The window keeps a non-owning
/// handle. `None` removes it.
pub fn set_workspace_extension(
    window: &mut impl PlatformWindowProperties,
    extension: Option<&Rc<RefCell<dyn WorkspaceExtension>>>,
) {
    let value = extension.map(|extension| Box::new(Rc::downgrade(extension)));
    window
        .properties_mut()
        .set_owned_property(&WORKSPACE_EXTENSION_KEY, value);
}

/// `GetWorkspaceExtension(window)`. `None` if none is set, or if the extension
/// has been dropped.
pub fn get_workspace_extension(
    window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn WorkspaceExtension>>> {
    window
        .properties()
        .get_owned_property(&WORKSPACE_EXTENSION_KEY)
        .and_then(Weak::upgrade)
}
