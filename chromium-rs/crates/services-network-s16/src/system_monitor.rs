// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::SystemMonitor` that `DeviceNotifier` uses: the devices
//! changed observers and `ProcessDevicesChanged`. The port of
//! `base/system/system_monitor.cc` is not in any slice, so this is a small
//! stand-in. It does not count towards the lines of this crate.
//!
//! The C++ class is a process-wide singleton (`Get()`). Here the monitor is
//! passed to the code that needs it, so that tests do not share state.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `base::SystemMonitor::DeviceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    /// Audio device, e.g., microphone.
    Audio,
    /// Video capture device, e.g., webcam.
    VideoCapture,
    /// Other devices.
    Unknown,
}

/// `base::SystemMonitor::DevicesChangedObserver`.
pub trait DevicesChangedObserver {
    fn on_devices_changed(&self, device_type: DeviceType);
}

/// `base::SystemMonitor`: the observers are held weakly, as C++ holds raw
/// pointers that the observer removes itself from.
#[derive(Default)]
pub struct SystemMonitor {
    observers: ObserverList<dyn DevicesChangedObserver>,
}

impl SystemMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddDevicesChangedObserver`.
    pub fn add_devices_changed_observer(&self, observer: &Rc<dyn DevicesChangedObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveDevicesChangedObserver`.
    pub fn remove_devices_changed_observer(&self, observer: &Rc<dyn DevicesChangedObserver>) {
        self.observers.remove(observer);
    }

    /// `ProcessDevicesChanged`: notifies every observer, in the order that
    /// they were added.
    pub fn process_devices_changed(&self, device_type: DeviceType) {
        self.observers
            .notify(|observer| observer.on_devices_changed(device_type));
    }
}
