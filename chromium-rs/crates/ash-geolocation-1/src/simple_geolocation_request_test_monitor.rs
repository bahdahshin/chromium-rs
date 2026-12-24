// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Observes the requests as they start, for the tests.
//!
//! Ports `simple_geolocation_request_test_monitor.h` and `.cc`. The C++ has a
//! global hook. Here the hook is per thread, so that tests run in parallel do
//! not see each other's monitors.

use std::cell::RefCell;
use std::rc::Rc;

use crate::simple_geolocation_request::SimpleGeolocationRequest;

/// Gets told when a request's load starts. The C++ also has `OnRequestCreated`,
/// which is not ported (see the crate documentation).
pub trait SimpleGeolocationRequestTestMonitor {
    /// Called just before the load of a request starts.
    fn on_start(&self, request: &SimpleGeolocationRequest);
}

thread_local! {
    static TEST_MONITOR: RefCell<Option<Rc<dyn SimpleGeolocationRequestTestMonitor>>> =
        const { RefCell::new(None) };
}

/// Sets the monitor of this thread. `None` removes it.
pub fn set_test_monitor(monitor: Option<Rc<dyn SimpleGeolocationRequestTestMonitor>>) {
    TEST_MONITOR.with(|slot| *slot.borrow_mut() = monitor);
}

/// The monitor of this thread, if one is set.
pub(crate) fn current_test_monitor() -> Option<Rc<dyn SimpleGeolocationRequestTestMonitor>> {
    TEST_MONITOR.with(|slot| slot.borrow().clone())
}
