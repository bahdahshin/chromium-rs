// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/system/power/power_button_controller_base.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton;

/// `ash::PowerButtonControllerBase`.
pub trait PowerButtonControllerBase {
    /// Handles events from ARC++ to open the power button menu. As this is not
    /// called from the physical power button, it may behave differently, for
    /// example without running pre-shutdown.
    fn on_arc_power_button_menu_event(&self);

    /// Cancels the ongoing power button behavior. This can be called while the
    /// button is still held to prevent any action from being taken on release.
    fn cancel_power_button_event(&self);
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn PowerButtonControllerBase>>> = const { RefCell::new(None) };
}

/// `PowerButtonControllerBase::Get()`: the global controller, or `None`.
pub fn get() -> Option<Rc<dyn PowerButtonControllerBase>> {
    singleton::get(&INSTANCE)
}

/// `PowerButtonControllerBase::PowerButtonControllerBase()`: makes `instance`
/// the global one.
pub fn set_instance(instance: &Rc<dyn PowerButtonControllerBase>) {
    let registered = singleton::register(&INSTANCE, instance);
    debug_assert!(registered, "PowerButtonControllerBase: an instance exists");
}
