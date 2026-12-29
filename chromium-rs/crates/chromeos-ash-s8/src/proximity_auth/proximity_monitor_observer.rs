// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/proximity_monitor_observer.h`.

/// Observer of a `ProximityMonitor`.
pub trait ProximityMonitorObserver {
    /// The proximity state of the remote device changed.
    fn on_proximity_state_changed(&self);
}
