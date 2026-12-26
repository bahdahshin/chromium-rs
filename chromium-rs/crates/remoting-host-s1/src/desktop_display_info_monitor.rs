// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Watches the displays for changes. Ports `remoting/host/desktop_display_info_monitor.h`.

use std::rc::Rc;

use chromium_base::observers::Subscription;

use crate::desktop_display_info::DesktopDisplayInfo;

/// `DesktopDisplayInfoMonitor`.
pub trait DesktopDisplayInfoMonitor {
    /// Starts watching for changes, and reports them to the callbacks. Does
    /// nothing if the monitor is already started.
    fn start(&mut self);

    /// True if the monitor has started.
    fn is_started(&self) -> bool;

    /// The latest display info, or `None` if it has not been fetched yet.
    fn get_latest_display_info(&self) -> Option<&DesktopDisplayInfo>;

    /// Adds a callback that runs when the display info changes, or when the
    /// first info is available after `start`. The subscription keeps the
    /// callback registered while it is alive.
    fn add_callback(&mut self, callback: Rc<dyn Fn()>) -> Subscription;
}
