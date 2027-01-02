// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/quick_pair/public/cpp/not_discoverable_advertisement.{h,cc}`.
//!
//! The C++ struct is a plain value with public fields, so the port is too.
//! Its copy and move operations are the Rust ones.

use chromeos_ash_s37::battery_notification::BatteryNotification;

/// The data of a Fast Pair not-discoverable advertisement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotDiscoverableAdvertisement {
    /// The account key filter.
    pub account_key_filter: Vec<u8>,
    /// Whether the UI should be shown.
    pub show_ui: bool,
    /// The salt.
    pub salt: Vec<u8>,
    /// The battery state, when the advertisement carries it.
    pub battery_notification: Option<BatteryNotification>,
}

impl NotDiscoverableAdvertisement {
    /// The constructor with all four fields.
    pub fn new(
        account_key_filter: Vec<u8>,
        show_ui: bool,
        salt: Vec<u8>,
        battery_notification: Option<BatteryNotification>,
    ) -> Self {
        Self {
            account_key_filter,
            show_ui,
            salt,
            battery_notification,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty_and_hidden() {
        let advertisement = NotDiscoverableAdvertisement::default();
        assert!(advertisement.account_key_filter.is_empty());
        assert!(!advertisement.show_ui);
        assert!(advertisement.salt.is_empty());
        assert_eq!(None, advertisement.battery_notification);
    }

    #[test]
    fn new_keeps_each_field() {
        let advertisement = NotDiscoverableAdvertisement::new(
            vec![1, 2],
            true,
            vec![3],
            Some(BatteryNotification::default()),
        );
        assert_eq!(vec![1, 2], advertisement.account_key_filter);
        assert!(advertisement.show_ui);
        assert_eq!(vec![3], advertisement.salt);
        assert_eq!(
            Some(BatteryNotification::default()),
            advertisement.battery_notification
        );
        assert_eq!(advertisement.clone(), advertisement);
    }
}
