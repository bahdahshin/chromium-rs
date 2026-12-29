// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/host_status_monitor.{h,cc}`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

use crate::host_status_observer::HostStatusObserver;

/// Helper used to deliver host status notifications to observers.
///
/// The C++ class is reference counted, so it is used through `Rc`.
#[derive(Default)]
pub struct HostStatusMonitor {
    observers: ObserverList<dyn HostStatusObserver>,
}

impl HostStatusMonitor {
    /// Adds `observer` to the list of status observers.
    pub fn add_status_observer(&self, observer: &Rc<dyn HostStatusObserver>) {
        self.observers.add(observer);
    }

    /// Removes `observer` from the list of status observers.
    pub fn remove_status_observer(&self, observer: &Rc<dyn HostStatusObserver>) {
        self.observers.remove(observer);
    }

    /// The list of observers, for notifying them.
    pub fn observers(&self) -> &ObserverList<dyn HostStatusObserver> {
        &self.observers
    }
}
