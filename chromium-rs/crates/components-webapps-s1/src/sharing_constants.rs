// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sharing_message/sharing_constants.{h,cc}`.

use chromium_base::time::TimeDelta;
use net_base_s3::backoff_entry::Policy as BackoffPolicy;

/// `kSharingFCMAppID`.
pub const SHARING_FCM_APP_ID: &str = "com.google.chrome.sharing.fcm";
/// `kSharingSenderID`.
pub const SHARING_SENDER_ID: &str = "379932496580";
/// `kSharingDeviceExpiration`: two days.
pub const SHARING_DEVICE_EXPIRATION: TimeDelta = TimeDelta::from_days(2);
/// `kSharingMessageTTL`.
pub const SHARING_MESSAGE_TTL: TimeDelta = TimeDelta::from_secs(16);
/// `kSharingAckMessageTTL`.
pub const SHARING_ACK_MESSAGE_TTL: TimeDelta = TimeDelta::from_secs(8);
/// `kRetryBackoffPolicy`.
pub const RETRY_BACKOFF_POLICY: BackoffPolicy = BackoffPolicy {
    // Number of initial errors (in sequence) to ignore before applying
    // exponential back-off rules.
    num_errors_to_ignore: 0,
    // Initial delay: 5 minutes, in milliseconds.
    initial_delay_ms: 5 * 60 * 1000,
    // Factor by which the waiting time is multiplied.
    multiply_factor: 2.0,
    // Fuzzing fraction: 10% spreads requests between 90% and 100% of the time.
    jitter_factor: 0.1,
    // No maximum delay.
    maximum_backoff_ms: -1,
    // Never discard an entry.
    entry_lifetime_ms: -1,
    // The initial delay is used only once back-off has started.
    always_use_initial_delay: false,
};
/// `kMaxDevicesShown`.
pub const MAX_DEVICES_SHOWN: i32 = 10;
/// `kSubMenuFirstDeviceCommandId`.
pub const SUB_MENU_FIRST_DEVICE_COMMAND_ID: i32 = 2150;
/// `kSubMenuLastDeviceCommandId`.
pub const SUB_MENU_LAST_DEVICE_COMMAND_ID: i32 =
    SUB_MENU_FIRST_DEVICE_COMMAND_ID + MAX_DEVICES_SHOWN - 1;

/// `sharing::SharingFeatureName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SharingFeatureName {
    Unknown = 0,
    SmsRemoteFetcher = 1,
}

impl SharingFeatureName {
    /// `kMaxValue`: the last entry.
    pub const MAX_VALUE: SharingFeatureName = SharingFeatureName::SmsRemoteFetcher;
}

/// `sharing::SharingDevicePlatform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SharingDevicePlatform {
    Unknown = 0,
    Android = 1,
    ChromeOs = 2,
    Ios = 3,
    Linux = 4,
    Mac = 5,
    Windows = 6,
    Server = 7,
}

/// `sharing::SharingChannelType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SharingChannelType {
    Unknown = 0,
    FcmSenderId = 1,
    Server = 2,
    WebRtc = 3,
    IosPush = 4,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_ids_cover_the_devices_shown() {
        assert_eq!(SUB_MENU_FIRST_DEVICE_COMMAND_ID, 2150);
        assert_eq!(SUB_MENU_LAST_DEVICE_COMMAND_ID, 2159);
        assert_eq!(
            SUB_MENU_LAST_DEVICE_COMMAND_ID - SUB_MENU_FIRST_DEVICE_COMMAND_ID + 1,
            MAX_DEVICES_SHOWN
        );
    }

    #[test]
    fn durations() {
        assert_eq!(
            SHARING_DEVICE_EXPIRATION,
            TimeDelta::from_secs(2 * 24 * 60 * 60)
        );
        assert_eq!(SHARING_MESSAGE_TTL, TimeDelta::from_secs(16));
        assert_eq!(SHARING_ACK_MESSAGE_TTL, TimeDelta::from_secs(8));
    }

    #[test]
    fn retry_backoff_policy_values() {
        assert_eq!(RETRY_BACKOFF_POLICY.num_errors_to_ignore, 0);
        assert_eq!(RETRY_BACKOFF_POLICY.initial_delay_ms, 300_000);
        assert_eq!(RETRY_BACKOFF_POLICY.multiply_factor, 2.0);
        assert_eq!(RETRY_BACKOFF_POLICY.jitter_factor, 0.1);
        assert_eq!(RETRY_BACKOFF_POLICY.maximum_backoff_ms, -1);
        assert_eq!(RETRY_BACKOFF_POLICY.entry_lifetime_ms, -1);
        const { assert!(!RETRY_BACKOFF_POLICY.always_use_initial_delay) };
    }

    #[test]
    fn enum_values_follow_the_order() {
        assert_eq!(SharingFeatureName::MAX_VALUE as i32, 1);
        assert_eq!(SharingDevicePlatform::Server as i32, 7);
        assert_eq!(SharingChannelType::IosPush as i32, 4);
    }

    #[test]
    fn string_constants() {
        assert_eq!(SHARING_FCM_APP_ID, "com.google.chrome.sharing.fcm");
        assert_eq!(SHARING_SENDER_ID, "379932496580");
    }
}
