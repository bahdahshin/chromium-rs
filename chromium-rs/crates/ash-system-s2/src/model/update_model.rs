// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/model/update_model.{h,cc}`.

use std::rc::Rc;

use ash_public_s4::update_types::{DeferredUpdateState, RelaunchNotificationState, UpdateSeverity};
use chromium_base::observers::ObserverList;

/// Observer of [`UpdateModel`].
pub trait UpdateObserver {
    fn on_update_available(&self);
}

/// Model to store system update availability.
#[derive(Default)]
pub struct UpdateModel {
    update_required: bool,
    severity: UpdateSeverity,
    factory_reset_required: bool,
    rollback: bool,
    relaunch_notification_state: RelaunchNotificationState,
    update_over_cellular_available: bool,
    update_deferred: DeferredUpdateState,
    show_eol_notice: bool,
    show_extended_updates_notice: bool,
    observers: ObserverList<dyn UpdateObserver>,
}

impl UpdateModel {
    /// Creates a model with no update available.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `observer`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn UpdateObserver>) {
        self.observers.add(observer);
    }

    /// Removes `observer`.
    pub fn remove_observer(&self, observer: &Rc<dyn UpdateObserver>) {
        self.observers.remove(observer);
    }

    /// Stores that a software update is available. The state persists until
    /// reboot.
    pub fn set_update_available(
        &mut self,
        severity: UpdateSeverity,
        factory_reset_required: bool,
        rollback: bool,
    ) {
        self.update_required = true;
        self.update_deferred = DeferredUpdateState::None;
        self.severity = severity;
        self.factory_reset_required = factory_reset_required;
        self.rollback = rollback;
        self.notify_update_available();
    }

    /// Stores the state of the notification according to the
    /// RelaunchNotification policy. The state persists until reboot or another
    /// call to this function.
    pub fn set_relaunch_notification_state(
        &mut self,
        relaunch_notification_state: RelaunchNotificationState,
    ) {
        self.relaunch_notification_state = relaunch_notification_state;
        self.notify_update_available();
    }

    /// If `available` is true, an update is available but the user's agreement
    /// is required because the connection is cellular. If `available` is
    /// false, the user's one time permission has been granted.
    pub fn set_update_over_cellular_available(&mut self, available: bool) {
        self.update_over_cellular_available = available;
        self.notify_update_available();
    }

    /// Stores the deferred update state.
    pub fn set_update_deferred(&mut self, state: DeferredUpdateState) {
        self.update_deferred = state;
        self.notify_update_available();
    }

    /// Sets whether a notice about the device reaching end of life should be
    /// shown.
    pub fn set_show_eol_notice(&mut self, show: bool) {
        self.show_eol_notice = show;
    }

    /// Sets whether a notice about extended updates support should be shown.
    pub fn set_show_extended_updates_notice(&mut self, show: bool) {
        self.show_extended_updates_notice = show;
    }

    /// The severity of the update. Over a cellular connection the severity is
    /// low.
    pub fn severity(&self) -> UpdateSeverity {
        // crbug.com/41438408 tracks adjusting the severity by the time that has
        // passed since an update became available over a cellular connection.
        if self.update_over_cellular_available {
            UpdateSeverity::Low
        } else {
            self.severity
        }
    }

    /// Sets `update_required` back to false.
    pub fn reset_update_available(&mut self) {
        self.update_required = false;
        self.update_deferred = DeferredUpdateState::None;
        self.notify_update_available();
    }

    pub fn update_required(&self) -> bool {
        self.update_required
    }

    pub fn factory_reset_required(&self) -> bool {
        self.factory_reset_required
    }

    pub fn rollback(&self) -> bool {
        self.rollback
    }

    pub fn relaunch_notification_state(&self) -> &RelaunchNotificationState {
        &self.relaunch_notification_state
    }

    pub fn update_over_cellular_available(&self) -> bool {
        self.update_over_cellular_available
    }

    pub fn update_deferred(&self) -> DeferredUpdateState {
        self.update_deferred
    }

    pub fn show_eol_notice(&self) -> bool {
        self.show_eol_notice
    }

    pub fn show_extended_updates_notice(&self) -> bool {
        self.show_extended_updates_notice
    }

    fn notify_update_available(&self) {
        self.observers
            .notify(|observer| observer.on_update_available());
    }
}
