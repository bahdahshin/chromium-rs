// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/night_light_controller.h` and `.cc`: the controller of the
//! night light.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;

use crate::singleton::{self, Registration};

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn NightLightController>>> = const { RefCell::new(None) };
}

/// `ash::NightLightController::Observer`. Does nothing by default.
pub trait NightLightObserver {
    /// The night light status changed.
    fn on_night_light_enabled_changed(&self, _enabled: bool) {}
}

/// The observer list of a `NightLightController` implementation. The C++ base
/// class holds it as `observers_`.
#[derive(Default)]
pub struct NightLightObservers(ObserverList<dyn NightLightObserver>);

impl NightLightObservers {
    /// `AddObserver`.
    pub fn add(&self, observer: &Rc<dyn NightLightObserver>) {
        self.0.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove(&self, observer: &Rc<dyn NightLightObserver>) {
        self.0.remove(observer);
    }

    /// Calls `call` for each observer, in the order they were added.
    pub fn notify(&self, call: impl FnMut(&(dyn NightLightObserver + 'static))) {
        self.0.notify(call);
    }
}

/// `ash::NightLightController`.
pub trait NightLightController {
    /// Whether Night Light is enabled.
    fn is_night_light_enabled(&self) -> bool;

    /// Adds an observer.
    fn add_observer(&self, observer: &Rc<dyn NightLightObserver>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn NightLightObserver>);
}

impl dyn NightLightController {
    /// `NightLightController::GetInstance()`.
    pub fn get_instance() -> Option<Rc<dyn NightLightController>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `controller` as the singleton of this thread.
///
/// # Panics
///
/// Panics if another controller of this thread is still registered.
pub fn register(
    controller: &Rc<dyn NightLightController>,
) -> Registration<dyn NightLightController> {
    singleton::register(&INSTANCE, controller)
}
