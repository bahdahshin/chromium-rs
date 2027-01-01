// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_active_state_manager/browser_active_state_manager_unittest.cc`.
//!
//! `FromReturnsInstance` is not ported: it tests the user data lookup, which is
//! not part of the generic manager (see the module documentation).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock};

use crate::browser_active_state_manager::{BrowserActiveStateManager, UserActionRecorder};

/// The window of the tests. `MockBrowserWindowInterface` stands in for it.
struct FakeWindow;

#[derive(Default)]
struct FakeActions(RefCell<Vec<String>>);

impl UserActionRecorder for FakeActions {
    fn record_action(&self, action: &str) {
        self.0.borrow_mut().push(action.to_string());
    }
}

struct Fixture {
    window: FakeWindow,
    histograms: Histograms,
    actions: Rc<FakeActions>,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        Self {
            window: FakeWindow,
            histograms: Histograms::default(),
            actions: Rc::new(FakeActions::default()),
            clock: TestClock::default(),
        }
    }

    fn manager(&self) -> BrowserActiveStateManager<'_, FakeWindow> {
        BrowserActiveStateManager::new(
            &self.window,
            Rc::new(self.clock.clone()),
            self.histograms.clone(),
            Rc::clone(&self.actions) as Rc<dyn UserActionRecorder>,
        )
    }
}

#[test]
fn initial_state_inactive() {
    let fx = Fixture::new();
    let manager = fx.manager();
    assert!(!manager.is_active());
}

#[test]
fn state_change_and_callbacks() {
    let fx = Fixture::new();
    let manager = fx.manager();
    let active_calls = Rc::new(Cell::new(0));
    let inactive_calls = Rc::new(Cell::new(0));
    let active_counter = Rc::clone(&active_calls);
    let inactive_counter = Rc::clone(&inactive_calls);
    let _active_sub = manager.register_did_become_active(move |_window: &FakeWindow| {
        active_counter.set(active_counter.get() + 1);
    });
    let _inactive_sub = manager.register_did_become_inactive(move |_window: &FakeWindow| {
        inactive_counter.set(inactive_counter.get() + 1);
    });

    manager.did_become_active();
    assert!(manager.is_active());
    assert_eq!(active_calls.get(), 1);
    // Calling did_become_active while already active should do nothing extra.
    manager.did_become_active();
    assert!(manager.is_active());
    assert_eq!(active_calls.get(), 1);

    manager.did_become_inactive();
    assert!(!manager.is_active());
    assert_eq!(inactive_calls.get(), 1);
    // Calling did_become_inactive while already inactive should do nothing extra.
    manager.did_become_inactive();
    assert!(!manager.is_active());
    assert_eq!(inactive_calls.get(), 1);

    assert_eq!(
        fx.histograms.count(
            "Browser.Window.ListenerObservation.ActiveChanged.IsActive",
            1
        ),
        1
    );
    assert_eq!(
        fx.histograms.count(
            "Browser.Window.ListenerObservation.ActiveChanged.IsActive",
            0
        ),
        1
    );
    // The clock is high resolution, so each change records its duration.
    assert_eq!(
        fx.histograms
            .total("Browser.Window.ListenerObservation.DispatchDuration.ActiveChanged"),
        2
    );
    assert_eq!(fx.actions.0.borrow().as_slice(), ["ActiveBrowserChanged"]);
    let _ = fx.clock.now_ticks();
}
