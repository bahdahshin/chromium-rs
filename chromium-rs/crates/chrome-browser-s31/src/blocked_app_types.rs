// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/on_device_controls/blocked_app_types.{h,cc}`.
//!
//! `LOG(WARNING)` calls are left out. The warnings only log the state, and do
//! not change it.

use std::collections::BTreeMap;

use chromium_base::time::Time;

use crate::time_util::time_now;

/// `LocalAppState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum LocalAppState {
    /// App is not blocked by on device controls.
    Available = 0,
    /// App installed and blocked by on device controls.
    Blocked = 1,
    /// App uninstalled and blocked by on device controls. Used to block the app
    /// upon reinstallation.
    BlockedUninstalled = 2,
}

/// `BlockedAppDetails`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockedAppDetails {
    /// The timestamp when the app was blocked.
    block_timestamp: Time,
    /// The timestamp when the app was uninstalled. If not populated, the app is
    /// currently installed.
    uninstall_timestamp: Option<Time>,
}

impl Default for BlockedAppDetails {
    /// `BlockedAppDetails()`: blocked now.
    fn default() -> Self {
        Self::new(time_now())
    }
}

impl BlockedAppDetails {
    /// `explicit BlockedAppDetails(base::Time block_timestamp)`.
    pub fn new(block_timestamp: Time) -> Self {
        Self {
            block_timestamp,
            uninstall_timestamp: None,
        }
    }

    /// `BlockedAppDetails(base::Time block_timestamp, base::Time
    /// uninstall_timestamp)`.
    pub fn with_uninstall_timestamp(block_timestamp: Time, uninstall_timestamp: Time) -> Self {
        Self {
            block_timestamp,
            uninstall_timestamp: Some(uninstall_timestamp),
        }
    }

    /// `block_timestamp()`.
    pub fn block_timestamp(&self) -> Time {
        self.block_timestamp
    }

    /// `uninstall_timestamp()`.
    pub fn uninstall_timestamp(&self) -> Option<Time> {
        self.uninstall_timestamp
    }

    /// `IsInstalled()`: whether the blocked app is currently installed.
    pub fn is_installed(&self) -> bool {
        self.uninstall_timestamp.is_none()
    }

    /// `MarkInstalled()`: marks the app as installed by clearing the uninstall
    /// timestamp.
    pub fn mark_installed(&mut self) {
        self.uninstall_timestamp = None;
    }

    /// `SetUninstallTimestamp()`: sets the un-installation timestamp, and marks
    /// the app as uninstalled.
    pub fn set_uninstall_timestamp(&mut self, timestamp: Time) {
        self.uninstall_timestamp = Some(timestamp);
    }

    /// `SetBlockTimestamp()`.
    pub fn set_block_timestamp(&mut self, timestamp: Time) {
        self.block_timestamp = timestamp;
    }
}

/// `BlockedAppMap`.
pub type BlockedAppMap = BTreeMap<String, BlockedAppDetails>;

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    #[test]
    fn app_details_with_block_timestamp() {
        let timestamp = time_now() + TimeDelta::from_hours(12);
        let details = BlockedAppDetails::new(timestamp);
        assert_eq!(timestamp, details.block_timestamp());
        assert_eq!(None, details.uninstall_timestamp());
        assert!(details.is_installed());
    }

    #[test]
    fn uninstalled_app_details() {
        let block_time = time_now() + TimeDelta::from_hours(12);
        let uninstall_time = time_now() + TimeDelta::from_days(30);
        let details = BlockedAppDetails::with_uninstall_timestamp(block_time, uninstall_time);
        assert_eq!(block_time, details.block_timestamp());
        assert!(!details.is_installed());
        assert_eq!(Some(uninstall_time), details.uninstall_timestamp());
    }

    #[test]
    fn mark_uninstalled() {
        let timestamp = Time::default();
        let mut details = BlockedAppDetails::with_uninstall_timestamp(timestamp, timestamp);
        assert!(!details.is_installed());
        details.mark_installed();
        assert!(details.is_installed());
    }

    #[test]
    fn set_block_timestamp() {
        let timestamp = time_now();
        let mut details = BlockedAppDetails::new(timestamp);
        assert_eq!(timestamp, details.block_timestamp());
        let new_block_time = time_now() + TimeDelta::from_minutes(30);
        details.set_block_timestamp(new_block_time);
        assert_eq!(new_block_time, details.block_timestamp());
    }

    #[test]
    fn set_uninstall_timestamp() {
        let mut details = BlockedAppDetails::default();
        assert_eq!(None, details.uninstall_timestamp());
        let uninstall_time = time_now() + TimeDelta::from_minutes(30);
        details.set_uninstall_timestamp(uninstall_time);
        assert_eq!(Some(uninstall_time), details.uninstall_timestamp());
    }
}
