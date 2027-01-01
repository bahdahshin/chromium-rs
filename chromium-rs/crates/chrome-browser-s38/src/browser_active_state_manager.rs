// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_active_state_manager/browser_active_state_manager.{h,cc}`.
//!
//! The manager is generic over the window type `B`, which stands for
//! `BrowserWindowInterface`, and it borrows the window, as the C++ holds a
//! `raw_ref`. The user data lookup (`From`) is not ported: its keys are per
//! concrete type, and the window type is not known here.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::time::{Clock, TimeTicks};

const ACTIVE_CHANGED_IS_ACTIVE: &str = "Browser.Window.ListenerObservation.ActiveChanged.IsActive";
const ACTIVE_CHANGED_DISPATCH_DURATION: &str =
    "Browser.Window.ListenerObservation.DispatchDuration.ActiveChanged";

/// `base::RecordAction`: records a user action by its name.
pub trait UserActionRecorder {
    fn record_action(&self, action: &str);
}

/// `BrowserActiveStateManager`: a feature controller responsible for managing
/// the active state of a browser window and notifying registered observers when
/// the active state changes. Instances must be accessed and destroyed on the
/// thread on which they are created (the UI thread).
pub struct BrowserActiveStateManager<'a, B: ?Sized + 'static> {
    /// `browser_`.
    browser: &'a B,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    user_actions: Rc<dyn UserActionRecorder>,
    /// The active state of this browser window.
    is_active: Cell<bool>,
    did_become_active_callback_list: CallbackList<B>,
    did_become_inactive_callback_list: CallbackList<B>,
}

impl<'a, B: ?Sized + 'static> BrowserActiveStateManager<'a, B> {
    /// `BrowserActiveStateManager(BrowserWindowInterface& browser)`. The clock
    /// times the observers, and the histograms and user actions receive the
    /// samples and actions that the C++ records.
    pub fn new(
        browser: &'a B,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        user_actions: Rc<dyn UserActionRecorder>,
    ) -> Self {
        Self {
            browser,
            clock,
            histograms,
            user_actions,
            is_active: Cell::new(false),
            did_become_active_callback_list: CallbackList::default(),
            did_become_inactive_callback_list: CallbackList::default(),
        }
    }

    /// `IsActive()`: returns true if the browser window is active.
    pub fn is_active(&self) -> bool {
        self.is_active.get()
    }

    /// `DidBecomeActive()`: called when the browser window becomes active.
    pub fn did_become_active(&self) {
        if self.is_active.get() {
            return;
        }
        self.is_active.set(true);
        self.histograms.record(ACTIVE_CHANGED_IS_ACTIVE, 1);
        let start = self.clock.now_ticks();
        self.did_become_active_callback_list.notify(self.browser);
        self.record_dispatch_duration(start);
        self.user_actions.record_action("ActiveBrowserChanged");
    }

    /// `DidBecomeInactive()`: called when the browser window becomes inactive.
    pub fn did_become_inactive(&self) {
        if !self.is_active.get() {
            return;
        }
        self.is_active.set(false);
        self.histograms.record(ACTIVE_CHANGED_IS_ACTIVE, 0);
        let start = self.clock.now_ticks();
        self.did_become_inactive_callback_list.notify(self.browser);
        self.record_dispatch_duration(start);
    }

    /// `RegisterDidBecomeActive(callback)`.
    pub fn register_did_become_active(&self, callback: impl Fn(&B) + 'static) -> Subscription {
        self.did_become_active_callback_list.add(callback)
    }

    /// `RegisterDidBecomeInactive(callback)`.
    pub fn register_did_become_inactive(&self, callback: impl Fn(&B) + 'static) -> Subscription {
        self.did_become_inactive_callback_list.add(callback)
    }

    /// Records how long the observers took, in microseconds, since `start`.
    fn record_dispatch_duration(&self, start: TimeTicks) {
        let elapsed = self.clock.now_ticks() - start;
        self.histograms
            .record(ACTIVE_CHANGED_DISPATCH_DURATION, elapsed.in_micros());
    }
}
