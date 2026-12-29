// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/proximity_monitor.{h,cc}`.

use std::rc::Rc;

use chromeos_ash_s8::proximity_auth::proximity_monitor_observer::ProximityMonitorObserver;
use chromium_base::observers::ObserverList;

/// The observers of a proximity monitor, which every monitor keeps.
#[derive(Default)]
pub struct ProximityMonitorBase {
    observers: ObserverList<dyn ProximityMonitorObserver>,
}

impl ProximityMonitorBase {
    /// Tells the observers that the proximity state changed.
    pub fn notify_proximity_state_changed(&self) {
        self.observers
            .notify(|observer| observer.on_proximity_state_changed());
    }
}

/// `proximity_auth::ProximityMonitor`: tells observers when the remote device
/// comes near or moves away.
pub trait ProximityMonitor {
    /// The observers that the implementation keeps, as the C++ base class does.
    fn base(&self) -> &ProximityMonitorBase;

    /// Activates the proximity monitor. No-op if the proximity monitor is already
    /// active.
    fn start(&self);

    /// Deactivates the proximity monitor. No-op if the proximity monitor is
    /// already inactive.
    fn stop(&self);

    /// Whether the remote device is close enough to the local device, given the
    /// user's current settings.
    fn is_unlock_allowed(&self) -> bool;

    /// Records the current proximity measurements to UMA. This should be called
    /// when the user successfully authenticates using proximity auth.
    fn record_proximity_metrics_on_auth_success(&self);

    /// `AddObserver`. Adding an observer again has no effect.
    fn add_observer(&self, observer: &Rc<dyn ProximityMonitorObserver>) {
        self.base().observers.add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn ProximityMonitorObserver>) {
        self.base().observers.remove(observer);
    }
}
