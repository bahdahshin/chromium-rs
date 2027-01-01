// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/power/auto_screen_brightness/brightness_monitor.h`: the
//! interface that reports the screen brightness changes of the user.
//!
//! The observers are `Rc`s, in an [`ObserverList`] that holds them weakly, as
//! the C++ observer list holds raw pointers.

use chromium_base::observers::ObserverList;
use std::rc::Rc;

/// `BrightnessMonitor::Status`. The values are persisted to logs, so they are
/// not renumbered. `kMaxValue` is `Disabled`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrightnessMonitorStatus {
    #[default]
    Initializing = 0,
    Success = 1,
    Disabled = 2,
}

/// `BrightnessMonitor::Observer`.
pub trait BrightnessMonitorObserver {
    /// Called when the brightness monitor is initialized.
    fn on_brightness_monitor_initialized(&self, success: bool);

    /// Called soon after the screen brightness is changed in response to a
    /// user request. Rapid changes are not reported; only the final change in
    /// a sequence is sent. `old_brightness_percent` is the brightness just
    /// before the user requested the change, and `new_brightness_percent` the
    /// final brightness after the change.
    fn on_user_brightness_changed(&self, old_brightness_percent: f64, new_brightness_percent: f64);

    /// Called for every user request, which is not consolidated like
    /// `on_user_brightness_changed`.
    fn on_user_brightness_change_requested(&self);
}

/// `BrightnessMonitor`: the calls that the interface has.
pub trait BrightnessMonitor {
    /// The observers of this monitor.
    fn observers(&self) -> &ObserverList<dyn BrightnessMonitorObserver>;

    /// Adds an observer.
    fn add_observer(&self, observer: &Rc<dyn BrightnessMonitorObserver>) {
        self.observers().add(observer);
    }

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn BrightnessMonitorObserver>) {
        self.observers().remove(observer);
    }
}
