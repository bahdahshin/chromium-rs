// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/host_scanner.h` and `.cc`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `HostScanner::Observer`.
pub trait Observer {
    fn scan_finished(&self);
}

/// `HostScanner`: the interface of the scanner. The observers are kept here.
pub trait HostScanner {
    /// The observers of the scanner. The provided methods use this list.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    fn is_scan_active(&self) -> bool;

    fn start_scan(&self);

    fn stop_scan(&self);

    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// `NotifyScanFinished()`: tells every observer that the scan finished.
    fn notify_scan_finished(&self) {
        self.observers().notify(|observer| observer.scan_finished());
    }
}
