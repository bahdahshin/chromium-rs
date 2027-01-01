// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/style/dark_light_mode_controller.h` and `.cc`: the dark and
//! light color mode.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton::{self, Registration};

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn DarkLightModeController>>> =
        const { RefCell::new(None) };
}

/// `ash::ColorModeObserver`, from `ash/public/cpp/style/color_mode_observer.h`,
/// which is not in this slice. Its method is the only one.
pub trait ColorModeObserver {
    /// Called when the color mode changes.
    fn on_color_mode_changed(&self, _dark_mode_enabled: bool) {}
}

/// `ash::DarkLightModeController`.
pub trait DarkLightModeController {
    fn add_observer(&self, observer: Rc<dyn ColorModeObserver>);

    fn remove_observer(&self, observer: &Rc<dyn ColorModeObserver>);

    /// True if the current color mode is DARK. The default mode is AUTO when the
    /// DarkLightMode feature is enabled, and DARK otherwise.
    fn is_dark_mode_enabled(&self) -> bool;

    /// Enables or disables dark mode for testing. Only works when the
    /// DarkLightMode feature is enabled.
    fn set_dark_mode_enabled_for_test(&self, enabled: bool);
}

impl dyn DarkLightModeController {
    /// `DarkLightModeController::Get()`.
    pub fn get() -> Option<Rc<dyn DarkLightModeController>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `controller` as the singleton of this thread.
///
/// # Panics
///
/// Panics if another controller of this thread is still registered.
pub fn register(
    controller: &Rc<dyn DarkLightModeController>,
) -> Registration<dyn DarkLightModeController> {
    singleton::register(&INSTANCE, controller)
}
