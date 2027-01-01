// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_active_state_manager/browser_active_state_manager_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::TestClock;

use crate::browser_active_state_manager::{
    ActiveStateHandle, BrowserActiveStateManager, UserActionRecorder,
};
use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;

/// The window of the tests. `MockBrowserWindowInterface` stands in for it. It
/// owns the host of its user data.
#[derive(Default)]
struct FakeWindow {
    host: UnownedUserDataHost,
}

impl FakeWindow {
    /// `GetUnownedUserDataHost()`.
    fn host(&self) -> &UnownedUserDataHost {
        &self.host
    }
}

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
            window: FakeWindow::default(),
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
fn from_returns_instance() {
    let fx = Fixture::new();
    let manager = BrowserActiveStateManager::new_registered(
        &fx.window,
        fx.window.host(),
        Rc::new(fx.clock.clone()),
        fx.histograms.clone(),
        Rc::clone(&fx.actions) as Rc<dyn UserActionRecorder>,
    );
    let found = ActiveStateHandle::from_host(fx.window.host());
    assert!(found.is_some_and(|handle| Rc::ptr_eq(&handle, &manager.handle())));
    // A dropped manager is no longer found.
    drop(manager);
    assert!(ActiveStateHandle::from_host(fx.window.host()).is_none());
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
    // `Run(&mock_browser_)`: the callbacks receive the window of the manager.
    let window_address = std::ptr::addr_of!(fx.window) as usize;
    let _active_sub = manager.register_did_become_active(move |window: &FakeWindow| {
        assert_eq!(std::ptr::addr_of!(*window) as usize, window_address);
        active_counter.set(active_counter.get() + 1);
    });
    let _inactive_sub = manager.register_did_become_inactive(move |window: &FakeWindow| {
        assert_eq!(std::ptr::addr_of!(*window) as usize, window_address);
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
}
