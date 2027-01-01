// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/child_accounts/parent_access_controller.h` and `.cc`.

use chromium_base::time::Time;
use components_user_manager_s1::account_id::AccountId;

/// Actions that might require parental approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupervisedAction {
    /// Unlock a Chromebook that is locked due to a Time Limit policy.
    UnlockTimeLimits,
    /// When Chrome is unable to automatically verify if the OS time is
    /// correct the user becomes able to change the clock manually.
    UpdateClock,
    /// Change the timezone from the settings page.
    UpdateTimezone,
    /// Add user flow.
    AddUser,
}

/// The result of parent access code validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParentCodeValidationResult {
    /// The parent code is valid.
    Valid,
    /// The parent code is invalid. This can also happen when the device
    /// configuration is outdated.
    Invalid,
    /// There is no matching parent access code configuration on the device.
    NoConfig,
    /// An internal error of the system that processes the parent access code.
    InternalError,
}

/// A single point of access for PIN requests about parent access. It shows
/// and hides the PIN UI and logs usage metrics.
pub trait ParentAccessController {
    /// Shows a standalone parent access dialog. `callback` runs with whether
    /// the code was accepted. Returns whether the dialog could be opened: it
    /// fails when another PIN dialog is already open.
    fn show_widget(
        &self,
        child_account_id: &AccountId,
        callback: Box<dyn FnOnce(bool)>,
        action: SupervisedAction,
        extra_dimmer: bool,
        validation_time: Time,
    ) -> bool;
}

interface_singleton!(ParentAccessController, INSTANCE, debug_assert);
