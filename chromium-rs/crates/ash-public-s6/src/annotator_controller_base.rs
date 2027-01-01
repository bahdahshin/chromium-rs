// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/annotator/annotator_controller_base.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton;

/// `ash::AnnotatorClient`. Its methods are in `annotator_client.h`, which no
/// crate of this tree has; this base class only hands the pointer on.
pub trait AnnotatorClient {}

/// `ash::AnnotatorControllerBase`.
pub trait AnnotatorControllerBase {
    /// Sets browser client.
    fn set_tool_client(&self, client: Option<Rc<dyn AnnotatorClient>>);

    /// Returns if the annotation canvas is available.
    fn get_annotator_availability(&self) -> bool;

    /// Called when the ink canvas has either succeeded or failed in
    /// initializing.
    fn on_canvas_initialized(&self, success: bool);

    /// Toggles the annotation tray UI and marker enabled state.
    fn toggle_annotation_tray(&self);

    /// Callback indicating availability of undo and redo functionalities.
    fn on_undo_redo_availability_changed(&self, undo_available: bool, redo_available: bool);
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn AnnotatorControllerBase>>> = const { RefCell::new(None) };
}

/// `AnnotatorControllerBase::Get()`. `None` where the C++ `DCHECK` would fail.
pub fn get() -> Option<Rc<dyn AnnotatorControllerBase>> {
    singleton::get(&INSTANCE)
}

/// `AnnotatorControllerBase::AnnotatorControllerBase()`: makes `instance` the
/// global one. The destructor of the C++ class clears the slot; here the slot
/// holds a `Weak`, so it is cleared when `instance` is dropped.
pub fn set_instance(instance: &Rc<dyn AnnotatorControllerBase>) {
    let registered = singleton::register(&INSTANCE, instance);
    debug_assert!(registered, "AnnotatorControllerBase: an instance exists");
}
