// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types that describe pending system updates, from
//! `ash/public/cpp/update_types.h`.

use chromium_base::time::TimeDelta;

/// Urgency of a pending software update. Sets the system tray update icon color.
/// These correspond to values in `UpgradeDetector`'s
/// `UpgradeNotificationAnnoyanceLevel` enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UpdateSeverity {
    #[default]
    None,
    VeryLow,
    Low,
    Elevated,
    Grace,
    High,
    Critical,
}

/// State for deferred system updates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeferredUpdateState {
    /// No deferred update available.
    #[default]
    None,
    /// Show deferred update available dialog.
    ShowDialog,
    /// Show deferred update available notification.
    ShowNotification,
}

/// Whether a relaunch is needed, and how urgently. Part of
/// [`RelaunchNotificationState`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RelaunchRequirementType {
    /// Relaunch is not required.
    #[default]
    None,
    /// Relaunch is recommended but not overdue.
    RecommendedNotOverdue,
    /// Relaunch is recommended and overdue.
    RecommendedAndOverdue,
    /// Relaunch is required until
    /// [`RelaunchNotificationState::rounded_time_until_reboot_required`].
    Required,
}

/// Which policy triggered the relaunch notification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PolicySource {
    /// Relaunch notifications are triggered by a user policy.
    #[default]
    User,
    /// Relaunch notifications are triggered by a device policy.
    Device,
}

/// Notification state for system updates, set by policies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RelaunchNotificationState {
    pub requirement_type: RelaunchRequirementType,
    pub policy_source: PolicySource,
    /// The remaining time until the device will restart itself, rounded to the
    /// nearest day, hour, minute, or second; depending on how far into the
    /// future it is.
    pub rounded_time_until_reboot_required: TimeDelta,
}
